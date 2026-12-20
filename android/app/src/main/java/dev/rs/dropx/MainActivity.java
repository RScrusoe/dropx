package dev.rs.dropx;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Insets;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.widget.BaseAdapter;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.net.HttpURLConnection;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Objects;
import java.util.Set;

public class MainActivity extends Activity {
    private static final int PICK_FILES = 1;

    private static final class Entry {
        final String name;
        final String path;
        final long size;
        final boolean folder;

        Entry(String name, String path, long size, boolean folder) {
            this.name = name;
            this.path = path;
            this.size = size;
            this.folder = folder;
        }
    }

    private final Handler main = new Handler(Looper.getMainLooper());
    private final List<Entry> entries = new ArrayList<>();
    private String folder = "/";
    private boolean showingMac;
    private String macProblem = "";
    private boolean connected;
    private Finder finder;

    private TextView connection;
    private TextView transfersTab;
    private TextView macTab;
    private TextView summary;
    private TextView summaryAction;
    private TextView empty;
    private TextView primary;
    private BaseAdapter adapter;

    private int ticks;

    private final Runnable ticker = new Runnable() {
        @Override
        public void run() {
            if (!connected && ++ticks % 8 == 0) refresh();
            render();
            main.postDelayed(this, 400);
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
        main.post(ticker);
        refresh();
        finder.start(found -> {
            if (!found.equals(Server.address(this))) use(found);
        }, () -> {
        });
    }

    @Override
    protected void onPause() {
        super.onPause();
        main.removeCallbacks(ticker);
        finder.stop();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (showingMac && !folder.equals("/")) {
            folder = folder.substring(0, folder.lastIndexOf('/', folder.length() - 2) + 1);
            refresh();
        } else {
            super.onBackPressed();
        }
    }

    private void buildUi() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.ime());
                v.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            } else {
                v.setFitsSystemWindows(true);
            }
            return insets;
        });

        TextView brand = Ui.text(this, 32, R.color.ink);
        brand.setText("dropx");
        brand.setTypeface(Typeface.create("sans-serif-black", Typeface.NORMAL));
        brand.setLetterSpacing(-0.03f);
        brand.setPadding(dp(20), dp(16), dp(20), 0);
        root.addView(brand);

        connection = Ui.text(this, 14, R.color.muted);
        connection.setPadding(dp(20), dp(6), dp(20), dp(14));
        connection.setOnClickListener(v -> editConnection());
        root.addView(connection);

        LinearLayout tabs = new LinearLayout(this);
        tabs.setPadding(dp(16), 0, dp(16), dp(8));
        transfersTab = tab("Transfers", false);
        macTab = tab("On Mac", true);
        tabs.addView(transfersTab, new LinearLayout.LayoutParams(0, dp(44), 1));
        tabs.addView(macTab, new LinearLayout.LayoutParams(0, dp(44), 1));
        root.addView(tabs);

        LinearLayout summaryRow = new LinearLayout(this);
        summaryRow.setGravity(Gravity.CENTER_VERTICAL);
        summaryRow.setPadding(dp(20), 0, dp(8), 0);
        summary = Ui.text(this, 13, R.color.muted);
        summary.setFontFeatureSettings("tnum");
        summaryRow.addView(summary, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        summaryAction = Ui.text(this, 14, R.color.up);
        summaryAction.setGravity(Gravity.CENTER);
        summaryAction.setPadding(dp(12), 0, dp(12), 0);
        summaryAction.setOnClickListener(v -> {
            if (showingMac) {
                refresh();
            } else {
                TransferService.queue.removeIf(Transfer::finished);
                render();
            }
        });
        summaryRow.addView(summaryAction, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(44)));
        root.addView(summaryRow);

        adapter = new BaseAdapter() {
            @Override
            public int getCount() {
                return showingMac ? entries.size() : TransferService.queue.size();
            }

            @Override
            public Object getItem(int position) {
                return position;
            }

            @Override
            public long getItemId(int position) {
                return position;
            }

            @Override
            public View getView(int position, View recycled, ViewGroup parent) {
                Row row = Objects.isNull(recycled) ? new Row(MainActivity.this) : (Row) recycled;
                if (showingMac) bind(row, entries.get(position));
                else bind(row, TransferService.queue.get(position));
                return row;
            }
        };
        ListView list = new ListView(this);
        list.setAdapter(adapter);
        list.setDivider(new android.graphics.drawable.ColorDrawable(getColor(R.color.rule)));
        list.setDividerHeight(1);
        list.setOnItemClickListener((p, v, position, id) -> {
            if (showingMac) open(entries.get(position));
            else tap(TransferService.queue.get(position));
        });

        empty = Ui.text(this, 16, R.color.muted);
        empty.setGravity(Gravity.CENTER);
        empty.setPadding(dp(40), 0, dp(40), 0);
        FrameLayout body = new FrameLayout(this);
        body.addView(list);
        body.addView(empty);
        root.addView(body, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));

        primary = Ui.text(this, 17, R.color.on_accent);
        primary.setGravity(Gravity.CENTER);
        primary.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        primary.setOnClickListener(v -> {
            if (showingMac) downloadAll();
            else pickFiles();
        });
        LinearLayout.LayoutParams wide = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(56));
        wide.setMargins(dp(16), dp(8), dp(16), dp(12));
        root.addView(primary, wide);

        setContentView(root);
        show(false);
    }

    private TextView tab(String label, boolean mac) {
        TextView t = Ui.text(this, 15, R.color.ink);
        t.setText(label);
        t.setGravity(Gravity.CENTER);
        t.setOnClickListener(v -> show(mac));
        return t;
    }

    private void show(boolean mac) {
        showingMac = mac;
        int accent = getColor(mac ? R.color.down : R.color.up);
        for (TextView t : new TextView[]{transfersTab, macTab}) {
            boolean selected = (t == macTab) == mac;
            t.setBackground(Ui.pill(this, selected ? getColor(mac ? R.color.down_fill : R.color.up_fill) : 0));
            t.setTextColor(getColor(selected ? R.color.ink : R.color.muted));
        }
        primary.setBackground(Ui.pill(this, accent));
        summaryAction.setTextColor(accent);
        if (mac) refresh();
        render();
    }

    private void render() {
        String address = Server.address(this);
        connection.setText(address.isEmpty() ? "Looking for your Mac. Tap to type its address."
                : connected ? "● Connected to " + address
                : "○ Can't reach " + address + ". Tap to change.");
        connection.setTextColor(getColor(connected ? R.color.down : R.color.muted));

        if (showingMac) {
            long files = entries.stream().filter(e -> !e.folder).count();
            summary.setText(folder.equals("/") ? "Shared folder" : Uri.decode(folder));
            summaryAction.setText("Refresh");
            primary.setText("Download all");
            primary.setVisibility(files > 0 ? View.VISIBLE : View.GONE);
            empty.setText(!macProblem.isEmpty() ? macProblem
                    : "Nothing here yet. Put files in the shared folder on your Mac and they appear here.");
        } else {
            int done = 0, finished = 0;
            long speed = 0;
            for (Transfer t : TransferService.queue) {
                if (t.state == Transfer.State.DONE) done++;
                if (t.finished()) finished++;
                speed += t.speed();
            }
            int total = TransferService.queue.size();
            summary.setText(total == 0 ? "" : done + " of " + total + " done"
                    + (speed > 0 ? ", " + Server.size(speed) + "/s" : ""));
            summaryAction.setText(finished > 0 ? "Clear finished" : "");
            primary.setText("Send files");
            primary.setVisibility(View.VISIBLE);
            empty.setText("Send files with the button below, or share them to dropx from any app.");
        }
        empty.setVisibility(adapter.getCount() == 0 ? View.VISIBLE : View.GONE);
        adapter.notifyDataSetChanged();

        if (TransferService.busy()) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    private void bind(Row row, Transfer t) {
        int accent = getColor(t.upload ? R.color.up : R.color.down);
        row.arrow.setText(t.upload ? "↑" : "↓");
        row.arrow.setTextColor(accent);
        row.title.setText(t.name);
        String size = Server.size(t.size);
        String detail;
        switch (t.state) {
            case WAITING:
                detail = "Waiting, " + size;
                break;
            case PREPARING:
                detail = "Checking file, " + t.percent() + "%";
                break;
            case MOVING: {
                detail = Server.size(t.done.get()) + " of " + size;
                long speed = t.speed();
                if (speed > 0) {
                    detail += ", " + Server.size(speed) + "/s, " + duration((t.size - t.done.get()) / speed) + " left";
                }
                break;
            }
            case RETRYING:
                detail = "Connection lost, retrying. " + t.percent() + "% kept";
                break;
            case DONE:
                detail = (t.upload ? "Sent, " : "Saved to Downloads, ") + size;
                break;
            case FAILED:
                detail = t.error + ". Tap to retry.";
                break;
            default:
                detail = "Cancelled. Tap to retry.";
        }
        row.detail.setText(detail);
        row.detail.setTextColor(getColor(t.state == Transfer.State.FAILED ? R.color.fail : R.color.muted));
        row.progress(t.finished() || t.state == Transfer.State.PREPARING ? 0 : t.percent(),
                getColor(t.upload ? R.color.up_fill : R.color.down_fill));
        boolean done = t.state == Transfer.State.DONE;
        row.action.setText(done ? "✓" : t.finished() ? "↻" : "✕");
        row.action.setTextColor(done ? accent : getColor(R.color.muted));
        row.action.setContentDescription(done ? "Done" : t.finished() ? "Retry" : "Cancel");
        row.action.setOnClickListener(v -> {
            if (!t.finished()) t.cancel();
            else tap(t);
            render();
        });
        row.action.setFocusable(false);
    }

    private void bind(Row row, Entry e) {
        row.arrow.setText(e.folder ? "▸" : "↓");
        row.arrow.setTextColor(getColor(R.color.down));
        row.title.setText(e.name);
        row.detail.setText(e.folder ? "Folder" : Server.size(e.size));
        row.detail.setTextColor(getColor(R.color.muted));
        row.progress(0, 0);
        row.action.setText("");
        row.action.setOnClickListener(null);
        row.action.setClickable(false);
    }

    private static String duration(long seconds) {
        if (seconds < 60) return Math.max(1, seconds) + " s";
        if (seconds < 3600) return seconds / 60 + " min " + seconds % 60 + " s";
        return seconds / 3600 + " h " + seconds % 3600 / 60 + " min";
    }

    private void tap(Transfer t) {
        if (t.state == Transfer.State.FAILED || t.state == Transfer.State.CANCELLED) {
            t.reset();
            TransferService.wake(this);
        } else if (t.state == Transfer.State.DONE && !t.upload) {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW)
                        .setDataAndType(t.uri, getContentResolver().getType(t.uri))
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
            } catch (ActivityNotFoundException e) {
                toast("No app can open this file. It is in Downloads.");
            }
        }
    }

    private void open(Entry e) {
        if (e.folder) {
            folder = e.path;
            refresh();
            return;
        }
        TransferService.queue.add(Transfer.download(e.path, e.name, e.size));
        TransferService.wake(this);
        show(false);
    }

    private void downloadAll() {
        for (Entry e : entries) {
            if (!e.folder) TransferService.queue.add(Transfer.download(e.path, e.name, e.size));
        }
        TransferService.wake(this);
        show(false);
    }

    private void editConnection() {
        LinearLayout form = new LinearLayout(this);
        form.setOrientation(LinearLayout.VERTICAL);
        form.setPadding(dp(20), dp(8), dp(20), 0);
        EditText address = field("Mac address, like 192.168.0.7:3923", InputType.TYPE_TEXT_VARIATION_URI);
        address.setText(Server.address(this));
        EditText password = field("Password, if the server has one", InputType.TYPE_TEXT_VARIATION_PASSWORD);
        password.setText(Server.prefs(this).getString("key", ""));
        form.addView(address);
        form.addView(password);
        List<String> recent = Server.recentAddresses(this);
        recent.remove(Server.address(this));
        if (!recent.isEmpty()) {
            TextView heading = Ui.text(this, 13, R.color.muted);
            heading.setText("Recent");
            heading.setPadding(0, dp(16), 0, 0);
            form.addView(heading);
        }
        for (String a : recent) {
            TextView choice = Ui.text(this, 16, R.color.up);
            choice.setText(a);
            choice.setGravity(Gravity.CENTER_VERTICAL);
            choice.setOnClickListener(v -> address.setText(a));
            form.addView(choice, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(44)));
        }
        new AlertDialog.Builder(this)
                .setTitle("Connect to your Mac")
                .setView(form)
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Connect", (d, w) -> {
                    Server.prefs(this).edit().putString("key", password.getText().toString()).apply();
                    use(address.getText().toString());
                })
                .show();
    }

    private EditText field(String hint, int variation) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setSingleLine(true);
        e.setTextSize(15);
        e.setInputType(InputType.TYPE_CLASS_TEXT | variation);
        return e;
    }

    private void use(String address) {
        Server.saveAddress(this, address);
        folder = "/";
        refresh();
    }

    private void handleShare(Intent intent) {
        String action = intent.getAction();
        if (!Intent.ACTION_SEND.equals(action) && !Intent.ACTION_SEND_MULTIPLE.equals(action)) return;
        setIntent(new Intent(this, MainActivity.class));
        send(TransferService.urisFrom(intent));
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
            send(TransferService.urisFrom(data));
        }
    }

    private void send(List<Uri> uris) {
        try {
            TransferService.upload(this, uris);
            show(false);
        } catch (SecurityException e) {
            toast("Not allowed to read that file");
        }
    }

    private void refresh() {
        Server server = Server.load(this);
        if (!server.isSet()) return;
        String path = folder;
        new Thread(() -> {
            List<Entry> found = new ArrayList<>();
            String problem = "";
            boolean reached = false;
            try {
                HttpURLConnection c = server.open(path + "?ls");
                try {
                    int code = c.getResponseCode();
                    reached = true;
                    if (code != 200) {
                        problem = code == 401 || code == 403 ? "Wrong password. Tap the line above to fix it."
                                : "The Mac replied with error " + code + ".";
                    } else {
                        JSONObject listing = new JSONObject(Server.readBody(c));
                        // copyparty answers 200 with an empty listing when the password is missing.
                        if (!listing.getJSONArray("perms").toString().contains("\"read\"")) {
                            problem = "Wrong password. Tap the line above to fix it.";
                        }
                        read(listing.getJSONArray("dirs"), path, true, found);
                        read(listing.getJSONArray("files"), path, false, found);
                    }
                } finally {
                    c.disconnect();
                }
            } catch (Exception e) {
                problem = "Can't reach your Mac. Check that copyparty is running and both are on the same Wi-Fi.";
            }
            boolean ok = reached;
            String message = problem;
            main.post(() -> {
                if (!path.equals(folder)) return;
                connected = ok;
                macProblem = message;
                entries.clear();
                entries.addAll(found);
                render();
            });
        }).start();
    }

    private static void read(JSONArray items, String base, boolean folders, List<Entry> into) throws Exception {
        Set<String> names = new HashSet<>();
        for (int i = 0; i < items.length(); i++) {
            names.add(Uri.decode(items.getJSONObject(i).getString("href").split("\\?")[0]));
        }
        for (int i = 0; i < items.length(); i++) {
            JSONObject item = items.getJSONObject(i);
            String href = item.getString("href");
            String name = Uri.decode(href.split("\\?")[0]).replaceAll("/$", "");
            // Half-received uploads show up as the file plus a .PARTIAL twin.
            if (name.startsWith(".") || name.endsWith(".PARTIAL")
                    || names.contains(name + ".PARTIAL") || names.contains("." + name + ".PARTIAL")) {
                continue;
            }
            into.add(new Entry(name, base + href, item.optLong("sz"), folders));
        }
    }

    private int dp(int v) {
        return Ui.dp(this, v);
    }

    private void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_SHORT).show();
    }
}
