package dev.rs.dropx;

import android.Manifest;
import android.app.Activity;
import android.app.DownloadManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.HorizontalScrollView;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.net.HttpURLConnection;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

public class MainActivity extends Activity {
    private static final int PICK_FILES = 1;

    private final Handler main = new Handler(Looper.getMainLooper());
    private final List<String> names = new ArrayList<>();
    private ArrayAdapter<String> adapter;
    private EditText url;
    private EditText key;
    private TextView status;
    private TextView listHeader;
    private TextView discovery;
    private LinearLayout recentRow;
    private Finder finder;

    private final Runnable statusTicker = new Runnable() {
        @Override
        public void run() {
            status.setText(UploadService.status);
            main.postDelayed(this, 500);
        }
    };

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        finder = new Finder(this);
        buildUi();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 0);
        }
        handleShare(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        handleShare(intent);
    }

    @Override
    protected void onResume() {
        super.onResume();
        main.post(statusTicker);
        refresh();
        findMac();
    }

    @Override
    protected void onPause() {
        super.onPause();
        main.removeCallbacks(statusTicker);
        finder.stop();
    }

    private void buildUi() {
        int pad = dp(16);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(pad, pad, pad, pad);
        root.setFitsSystemWindows(true);

        url = field("Mac address (auto-found, or type IP:port)", InputType.TYPE_TEXT_VARIATION_URI);
        key = field("Key (optional)", InputType.TYPE_TEXT_VARIATION_PASSWORD);
        url.setText(Server.address(this));
        key.setText(Server.prefs(this).getString("key", ""));
        root.addView(url);

        discovery = new TextView(this);
        discovery.setTextSize(12);
        root.addView(discovery);

        recentRow = new LinearLayout(this);
        HorizontalScrollView recentScroll = new HorizontalScrollView(this);
        recentScroll.setHorizontalScrollBarEnabled(false);
        recentScroll.addView(recentRow);
        root.addView(recentScroll);
        renderRecent();

        root.addView(key);

        LinearLayout row = new LinearLayout(this);
        row.addView(button("Save", v -> {
            Server.prefs(this).edit().putString("key", key.getText().toString()).apply();
            useAddress(url.getText().toString());
        }), weighted());
        row.addView(button("Send files", v -> pickFiles()), weighted());
        root.addView(row);

        status = new TextView(this);
        status.setPadding(0, dp(12), 0, dp(12));
        root.addView(status);

        LinearLayout headerRow = new LinearLayout(this);
        listHeader = new TextView(this);
        listHeader.setText("On Mac");
        listHeader.setTextSize(18);
        headerRow.addView(listHeader, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        headerRow.addView(button("Refresh", v -> refresh()));
        root.addView(headerRow);

        adapter = new ArrayAdapter<>(this, android.R.layout.simple_list_item_2, android.R.id.text1, new ArrayList<>());
        ListView list = new ListView(this);
        list.setAdapter(adapter);
        list.setOnItemClickListener((p, v, position, id) -> download(names.get(position)));
        root.addView(list, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));

        setContentView(root);
    }

    private void findMac() {
        discovery.setText("Looking for Mac on this Wi-Fi…");
        finder.start(found -> {
            discovery.setText("Found Mac at " + found);
            if (!found.equals(Server.address(this))) useAddress(found);
        }, () -> discovery.setText("Mac not found automatically. Is dropx.py running? Or type the address / tap a recent one."));
    }

    private void useAddress(String address) {
        Server.saveAddress(this, address);
        url.setText(Server.address(this));
        renderRecent();
        refresh();
    }

    private void renderRecent() {
        recentRow.removeAllViews();
        String current = Server.address(this);
        for (String address : Server.recentAddresses(this)) {
            if (address.equals(current)) continue;
            Button b = button(address, v -> useAddress(address));
            b.setAllCaps(false);
            b.setTextSize(12);
            recentRow.addView(b);
        }
    }

    private void handleShare(Intent intent) {
        String action = intent.getAction();
        if (!Intent.ACTION_SEND.equals(action) && !Intent.ACTION_SEND_MULTIPLE.equals(action)) return;
        setIntent(new Intent(this, MainActivity.class));
        upload(UploadService.urisFrom(intent));
    }

    private void pickFiles() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
        startActivityForResult(i, PICK_FILES);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == PICK_FILES && result == RESULT_OK && Objects.nonNull(data)) {
            upload(UploadService.urisFrom(data));
        }
    }

    private void upload(List<Uri> uris) {
        if (!Server.load(this).isSet()) {
            toast("Set the Mac address first");
            return;
        }
        if (uris.isEmpty()) return;
        try {
            UploadService.start(this, uris);
            UploadService.status = "Queued " + uris.size() + (uris.size() == 1 ? " file" : " files");
        } catch (SecurityException e) {
            toast("No permission to read the shared file");
        }
    }

    private void refresh() {
        Server server = Server.load(this);
        if (!server.isSet()) {
            listHeader.setText("On Mac (set address)");
            return;
        }
        listHeader.setText("On Mac (loading…)");
        new Thread(() -> {
            List<String> fetchedNames = new ArrayList<>();
            List<String> rows = new ArrayList<>();
            String error = null;
            try {
                HttpURLConnection c = server.open("/api/ls", "GET");
                try {
                    if (c.getResponseCode() != 200) throw new Exception("HTTP " + c.getResponseCode());
                    JSONArray files = new JSONArray(Server.readBody(c));
                    for (int k = 0; k < files.length(); k++) {
                        JSONObject f = files.getJSONObject(k);
                        fetchedNames.add(f.getString("name"));
                        rows.add(f.getString("name") + "\n" + Server.size(f.getLong("size")));
                    }
                } finally {
                    c.disconnect();
                }
            } catch (Exception e) {
                error = e.getMessage();
            }
            String finalError = error;
            main.post(() -> {
                names.clear();
                names.addAll(fetchedNames);
                adapter.clear();
                adapter.addAll(rows);
                listHeader.setText(Objects.isNull(finalError) ? "On Mac (" + names.size() + ")"
                        : "On Mac (offline: " + finalError + ")");
            });
        }).start();
    }

    // DownloadManager runs in the system process, so downloads keep going with the app closed.
    private void download(String name) {
        Server server = Server.load(this);
        DownloadManager.Request r = new DownloadManager.Request(Uri.parse(server.fileUrl(name)))
                .setTitle(name)
                .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name);
        if (!server.key.isEmpty()) r.addRequestHeader("X-Key", server.key);
        getSystemService(DownloadManager.class).enqueue(r);
        toast("Downloading " + name);
    }

    private EditText field(String hint, int variation) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setSingleLine(true);
        e.setInputType(InputType.TYPE_CLASS_TEXT | variation);
        return e;
    }

    private Button button(String text, View.OnClickListener onClick) {
        Button b = new Button(this);
        b.setText(text);
        b.setOnClickListener(onClick);
        return b;
    }

    private LinearLayout.LayoutParams weighted() {
        return new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1);
    }

    private int dp(int v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    private void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_SHORT).show();
    }
}
