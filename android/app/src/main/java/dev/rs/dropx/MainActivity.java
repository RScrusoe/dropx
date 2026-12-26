package dev.rs.dropx;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.Editable;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.text.format.DateUtils;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.widget.BaseAdapter;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONException;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;

public class MainActivity extends Activity {
    private static final int PICK_FILES = 1;
    private static final int PORT = 3923;
    private static final int FILTER_FROM = 9;
    private static final String[] SORTS = {"Newest", "Name", "Largest"};
    /** Labels for Transfer.Priority, in its order. */
    private static final String[] PRIORITIES = {"First", "Normal", "Last"};

    private final Handler main = new Handler(Looper.getMainLooper());
    private final List<Entry> entries = new ArrayList<>();
    private final List<Entry> shown = new ArrayList<>();
    private final List<MacFiles.Clip> clips = new ArrayList<>();
    private final Map<String, Entry> selected = new LinkedHashMap<>();
    private String folder = "/";
    private String sharedFolder = "";
    private String free = "";
    private String problem = "";
    private boolean showingMac;
    private boolean selecting;
    private boolean connected;
    private boolean disconnected;
    private boolean locked;
    private boolean searching;
    private boolean searched;
    private boolean refreshing;
    private boolean wasBusy;
    private int generation;
    private int searchGeneration;
    private volatile int folderGeneration;
    private int ticks;
    private Finder finder;

    private TextView status;
    private TextView where;
    private TextView retry;
    private TextView change;
    private TextView transfersTab;
    private TextView macTab;
    private TextView location;
    private EditText filter;
    private TextView summary;
    private TextView firstAction;
    private TextView secondAction;
    private TextView empty;
    private TextView primary;
    private TextView paste;
    private LinearLayout clipCard;
    private LinearLayout clipRows;
    private ScrollView clipScroll;
    private BaseAdapter adapter;

    private final Runnable ticker = new Runnable() {
        @Override
        public void run() {
            ticks++;
            if (!disconnected && !connected && ticks % 8 == 0) refresh();
            else if (!disconnected && !selecting && ticks % 10 == 0) refresh();
            if (!disconnected && !connected && ticks % 75 == 0) find();
            // Redrawing an idle screen only costs battery and blocks accessibility tools.
            if (wasBusy || TransferService.queue.stream().anyMatch(t -> !t.finished())) render();
            main.postDelayed(this, 400);
        }
    };

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        finder = new Finder(this);
        disconnected = Server.disconnected(this);
        buildUi();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, 0);
        }
        if (Objects.isNull(saved)) handleShare(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        handleShare(intent);
    }

    @Override
    protected void onResume() {
        super.onResume();
        searched = false;
        render();
        main.post(ticker);
        if (!disconnected) {
            if (Server.load(this).isSet()) refresh();
            else find();
            // A wake that the background refused (API 31+) left its items queued; try again now.
            if (TransferService.queue.stream().anyMatch(t -> t.state == Transfer.State.WAITING)) {
                TransferService.wake(this);
            }
        }
    }

    @Override
    protected void onPause() {
        super.onPause();
        main.removeCallbacks(ticker);
        finder.stop();
        searching = false;
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (selecting) stopSelecting();
        else if (showingMac && !folder.equals("/")) up();
        else super.onBackPressed();
    }

    private void buildUi() {
        LinearLayout root = column();
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.ime());
                v.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            } else {
                v.setFitsSystemWindows(true);
            }
            return insets;
        });
        buildHeader(root);

        LinearLayout tabs = new LinearLayout(this);
        tabs.setPadding(dp(16), 0, dp(16), dp(4));
        transfersTab = tab(false);
        macTab = tab(true);
        tabs.addView(transfersTab, new LinearLayout.LayoutParams(0, dp(48), 1));
        LinearLayout.LayoutParams second = new LinearLayout.LayoutParams(0, dp(48), 1);
        second.setMarginStart(dp(4));
        tabs.addView(macTab, second);
        root.addView(tabs);

        location = Ui.text(this, 14, R.color.ink);
        location.setSingleLine(true);
        location.setEllipsize(TextUtils.TruncateAt.START);
        location.setPadding(dp(16), dp(10), dp(16), dp(2));
        root.addView(location);

        filter = new EditText(this);
        filter.setHint("Search this folder");
        filter.setSingleLine(true);
        filter.setTextSize(15);
        filter.setBackground(Ui.pill(this, getColor(R.color.rule)));
        filter.setPadding(dp(16), dp(10), dp(16), dp(10));
        filter.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {
            }

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {
                arrange();
                render();
            }

            @Override
            public void afterTextChanged(Editable s) {
            }
        });
        LinearLayout.LayoutParams inset = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        inset.setMargins(dp(16), 0, dp(16), 0);
        root.addView(filter, inset);

        clipCard = new LinearLayout(this);
        clipCard.setOrientation(LinearLayout.VERTICAL);
        clipCard.setPadding(dp(14), dp(8), dp(14), dp(8));
        clipCard.setBackground(Ui.rounded(this, getColor(R.color.down_fill), 14));
        clipCard.setVisibility(View.GONE);
        TextView clipTitle = Ui.text(this, 12, R.color.muted);
        clipTitle.setText("Clipboard from Mac");
        clipTitle.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        clipCard.addView(clipTitle);
        clipRows = new LinearLayout(this);
        clipRows.setOrientation(LinearLayout.VERTICAL);
        clipScroll = new ScrollView(this);
        clipScroll.setVerticalScrollBarEnabled(false);
        clipScroll.addView(clipRows);
        clipCard.addView(clipScroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout.LayoutParams clipInset = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        clipInset.setMargins(dp(16), dp(4), dp(16), dp(4));
        root.addView(clipCard, clipInset);

        LinearLayout toolbar = new LinearLayout(this);
        toolbar.setGravity(Gravity.CENTER_VERTICAL);
        toolbar.setPadding(dp(16), 0, dp(8), 0);
        summary = Ui.text(this, 13, R.color.muted);
        summary.setFontFeatureSettings("tnum");
        summary.setSingleLine(true);
        summary.setEllipsize(TextUtils.TruncateAt.END);
        toolbar.addView(summary, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        firstAction = action(toolbar, v -> {
            if (!showingMac) {
                TransferService.queue.forEach(Transfer::cancel);
            } else if (selecting) {
                for (Entry e : shown) selected.put(e.path, e);
            } else {
                Server.prefs(this).edit().putInt("sort", (sort() + 1) % SORTS.length).apply();
                arrange();
            }
            render();
        });
        secondAction = action(toolbar, v -> {
            if (!showingMac) TransferService.queue.removeIf(Transfer::finished);
            else if (selecting) stopSelecting();
            else selecting = true;
            render();
        });
        root.addView(toolbar);

        root.addView(buildList(), new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        buildBottomBar(root);
        setContentView(root);
        show(false);
    }

    private void buildHeader(LinearLayout root) {
        LinearLayout brandRow = new LinearLayout(this);
        brandRow.setGravity(Gravity.CENTER_VERTICAL);
        brandRow.setPadding(dp(16), dp(10), dp(16), dp(2));

        ImageView mark = new ImageView(this);
        mark.setImageResource(R.drawable.ic_mark);
        mark.setScaleType(ImageView.ScaleType.FIT_CENTER);
        mark.setPadding(dp(3), dp(3), dp(3), dp(3));
        GradientDrawable badge = new GradientDrawable();
        badge.setColor(getColor(R.color.brand));
        badge.setCornerRadius(dp(7));
        mark.setBackground(badge);
        mark.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        brandRow.addView(mark, new LinearLayout.LayoutParams(dp(24), dp(24)));

        TextView brand = Ui.text(this, 20, R.color.ink);
        brand.setText("dropx");
        brand.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        brand.setLetterSpacing(-0.02f);
        LinearLayout.LayoutParams brandGap = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        brandGap.setMarginStart(dp(8));
        brandRow.addView(brand, brandGap);
        root.addView(brandRow);

        LinearLayout connection = new LinearLayout(this);
        connection.setGravity(Gravity.CENTER_VERTICAL);
        connection.setPadding(dp(16), dp(4), dp(16), dp(10));
        LinearLayout words = column();
        status = Ui.text(this, 15, R.color.ink);
        status.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        status.setSingleLine(true);
        where = Ui.text(this, 13, R.color.muted);
        where.setSingleLine(true);
        where.setEllipsize(TextUtils.TruncateAt.END);
        words.addView(status);
        words.addView(where);
        connection.addView(words, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));

        retry = Ui.button(this, "Retry", R.color.ink, R.color.rule);
        retry.setOnClickListener(v -> {
            refresh();
            find();
            render();
        });
        change = Ui.button(this, "Connect", R.color.up, R.color.up_fill);
        change.setOnClickListener(v -> ConnectionSheet.show(this, connected, new ConnectionSheet.Listener() {
            @Override
            public void connect(String address) {
                use(address);
            }

            @Override
            public void search() {
                setDisconnected(false);
                connected = false;
                find();
                render();
            }

            @Override
            public void disconnect(boolean stopServer) {
                MainActivity.this.disconnect(stopServer);
            }
        }));
        LinearLayout.LayoutParams gap = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(48));
        gap.setMarginStart(dp(8));
        connection.addView(retry, gap);
        connection.addView(change, new LinearLayout.LayoutParams(gap));
        root.addView(connection);
    }

    private View buildList() {
        adapter = new BaseAdapter() {
            @Override
            public int getCount() {
                return showingMac ? shown.size() : TransferService.queue.size();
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
                if (showingMac) bind(row, shown.get(position));
                else bind(row, TransferService.queue.get(position));
                return row;
            }
        };
        ListView list = new ListView(this);
        list.setAdapter(adapter);
        list.setDivider(new ColorDrawable(getColor(R.color.rule)));
        list.setDividerHeight(1);
        list.setOnItemClickListener((p, v, position, id) -> {
            if (showingMac) tap(shown.get(position));
            else tap(TransferService.queue.get(position));
            render();
        });
        list.setOnItemLongClickListener((p, v, position, id) -> {
            if (showingMac) {
                Entry e = shown.get(position);
                selecting = true;
                selected.put(e.path, e);
                render();
            } else {
                share(TransferService.queue.get(position));
            }
            return true;
        });

        empty = Ui.text(this, 16, R.color.muted);
        empty.setGravity(Gravity.CENTER);
        empty.setPadding(dp(40), 0, dp(40), 0);
        FrameLayout body = new FrameLayout(this);
        body.addView(list);
        body.addView(empty);
        return body;
    }

    private void buildBottomBar(LinearLayout root) {
        LinearLayout bar = new LinearLayout(this);
        bar.setPadding(dp(16), dp(8), dp(16), dp(12));
        bar.setBaselineAligned(false);
        primary = Ui.button(this, "", R.color.on_accent, R.color.up);
        primary.setTextSize(17);
        primary.setSingleLine(true);
        primary.setEllipsize(TextUtils.TruncateAt.END);
        primary.setOnClickListener(v -> {
            if (showingMac) download();
            else pickFiles();
        });
        bar.addView(primary, new LinearLayout.LayoutParams(0, dp(56), 1));
        paste = Ui.button(this, "Send clipboard", R.color.up, R.color.up_fill);
        paste.setOnClickListener(v -> sendClipboard());
        LinearLayout.LayoutParams side = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(56));
        side.setMarginStart(dp(8));
        bar.addView(paste, side);
        root.addView(bar);
    }

    private TextView tab(boolean mac) {
        TextView t = Ui.text(this, 15, R.color.ink);
        t.setGravity(Gravity.CENTER);
        t.setOnClickListener(v -> show(mac));
        return t;
    }

    private TextView action(LinearLayout into, View.OnClickListener onClick) {
        TextView t = Ui.text(this, 14, R.color.up);
        t.setGravity(Gravity.CENTER);
        t.setPadding(dp(12), 0, dp(12), 0);
        t.setOnClickListener(onClick);
        into.addView(t, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(48)));
        return t;
    }

    private void show(boolean mac) {
        showingMac = mac;
        selecting = false;
        selected.clear();
        int accent = getColor(mac ? R.color.down : R.color.up);
        for (TextView t : new TextView[]{transfersTab, macTab}) {
            boolean active = (t == macTab) == mac;
            t.setBackground(Ui.pill(this, active ? getColor(mac ? R.color.down_fill : R.color.up_fill) : 0));
            t.setTextColor(getColor(active ? R.color.ink : R.color.muted));
        }
        primary.setBackground(Ui.pill(this, accent));
        firstAction.setTextColor(accent);
        secondAction.setTextColor(accent);
        if (mac) refresh();
        render();
    }

    private void render() {
        renderConnection();
        long active = TransferService.queue.stream().filter(t -> !t.finished()).count();
        transfersTab.setText(active > 0 ? "Transfers (" + active + ")" : "Transfers");
        macTab.setText("On Mac");

        if (showingMac) renderMac();
        else renderTransfers();
        location.setVisibility(showingMac && connected ? View.VISIBLE : View.GONE);
        filter.setVisibility(showingMac && (entries.size() >= FILTER_FROM || filter.length() > 0)
                ? View.VISIBLE : View.GONE);
        clipCard.setVisibility(showingMac && !clips.isEmpty() ? View.VISIBLE : View.GONE);
        paste.setVisibility(showingMac ? View.GONE : View.VISIBLE);
        empty.setVisibility(adapter.getCount() == 0 ? View.VISIBLE : View.GONE);
        adapter.notifyDataSetChanged();

        boolean busy = active > 0;
        if (wasBusy && !busy) status.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
        wasBusy = busy;
        if (busy) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    private void renderConnection() {
        String address = Server.address(this);
        if (disconnected) {
            status.setText("Disconnected");
            where.setText(address.isEmpty() ? "Tap Connect to find your Mac" : "Tap Connect to reach " + address);
        } else if (connected && locked) {
            status.setText("Password needed");
            where.setText("Tap Connect and enter it");
        } else if (connected) {
            status.setText("● Connected");
            where.setText(free.isEmpty() ? address : address + ", " + free);
        } else if (searching) {
            status.setText("Looking for your Mac…");
            where.setText("This can take a few seconds");
        } else {
            status.setText("○ Not connected");
            where.setText(address.isEmpty() ? "Run dropx start on your Mac" : "No answer from " + address);
        }
        status.setTextColor(getColor(disconnected || !connected ? R.color.ink : locked ? R.color.fail : R.color.down));
        retry.setVisibility(connected || searching || disconnected ? View.GONE : View.VISIBLE);
        change.setText(connected && !locked && !disconnected ? "Change" : "Connect");
    }

    private void renderMac() {
        String root = sharedFolder.isEmpty() ? "Shared folder" : sharedFolder;
        long mounts = entries.stream().filter(e -> e.folder).count();
        if (!folder.equals("/")) {
            location.setText("‹  " + Uri.decode(folder.substring(0, folder.length() - 1)));
        } else {
            location.setText(mounts > 1 ? mounts + " shared folders on your Mac" : "Folder on Mac: " + root);
        }

        location.setOnClickListener(folder.equals("/") ? null : v -> up());

        long files = shown.stream().filter(e -> !e.folder).count();
        long bytes = shown.stream().filter(e -> !e.folder).mapToLong(e -> e.size).sum();
        if (selecting) {
            long picked = selected.values().stream().mapToLong(e -> e.size).sum();
            summary.setText(selected.size() + " selected" + (picked > 0 ? ", " + Server.size(picked) : ""));
            firstAction.setText("Select all");
            firstAction.setVisibility(View.VISIBLE);
            secondAction.setText("Cancel");
            secondAction.setVisibility(View.VISIBLE);
            primary.setText("Download " + selected.size() + (selected.size() == 1 ? " item" : " items"));
            primary.setVisibility(selected.isEmpty() ? View.INVISIBLE : View.VISIBLE);
        } else {
            summary.setText(files == 0 ? "" : files + (files == 1 ? " file, " : " files, ") + Server.size(bytes));
            firstAction.setText(shown.size() > 1 ? "Sort: " + SORTS[sort()] : "");
            firstAction.setVisibility(shown.size() > 1 ? View.VISIBLE : View.GONE);
            secondAction.setText(shown.isEmpty() ? "" : "Select");
            secondAction.setVisibility(shown.isEmpty() ? View.GONE : View.VISIBLE);
            long fresh = freshFiles().size();
            primary.setText(fresh > 0 && fresh < files ? "Download " + fresh + " new" : "Download all");
            primary.setVisibility(shown.isEmpty() ? View.INVISIBLE : View.VISIBLE);
        }
        empty.setText(disconnected ? "Disconnected. Tap Connect to see your Mac's files again."
                : !problem.isEmpty() ? problem
                : filter.length() > 0 ? "No file here matches that."
                : "Nothing here yet. Put files in " + root + " on your Mac and they appear here.");
    }

    private void renderTransfers() {
        int done = 0, finished = 0;
        long speed = 0, remaining = 0;
        for (Transfer t : TransferService.queue) {
            if (t.state == Transfer.State.DONE) done++;
            if (t.finished()) finished++;
            else remaining += t.remaining();
            speed += t.speed();
        }
        int total = TransferService.queue.size();
        String text = total == 0 ? "" : done + " of " + total + " done";
        if (speed > 0) text += ", " + Server.size(speed) + "/s, " + duration(remaining / speed) + " left";
        summary.setText(text);
        firstAction.setText(total - finished > 1 ? "Cancel all" : "");
        firstAction.setVisibility(total - finished > 1 ? View.VISIBLE : View.GONE);
        secondAction.setText(finished > 0 ? "Clear finished" : "");
        secondAction.setVisibility(finished > 0 ? View.VISIBLE : View.GONE);
        primary.setText("Send files");
        primary.setVisibility(View.VISIBLE);
        empty.setText("Send files with the button below, or share photos, files and links to dropx from any app.");
    }

    private void bind(Row row, Transfer t) {
        int accent = getColor(t.upload ? R.color.up : R.color.down);
        row.kind(t.name, false);
        row.tick(false);
        row.title.setText(t.name);
        row.detail.setText((t.upload ? "↑ " : "↓ ") + describe(t));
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
        row.action.setClickable(!done);
        row.priority.setVisibility(t.finished() ? View.GONE : View.VISIBLE);
        row.priority.setText(t.priority == Transfer.Priority.HIGH ? "▲"
                : t.priority == Transfer.Priority.LOW ? "▼" : "⇅");
        row.priority.setTextColor(t.priority == Transfer.Priority.HIGH ? accent : getColor(R.color.muted));
        row.priority.setContentDescription("Priority: " + PRIORITIES[t.priority.ordinal()]);
        row.priority.setOnClickListener(v -> choosePriority(t));
    }

    private void choosePriority(Transfer t) {
        new AlertDialog.Builder(this)
                .setTitle(t.name)
                .setSingleChoiceItems(PRIORITIES, t.priority.ordinal(), (dialog, which) -> {
                    t.priority = Transfer.Priority.values()[which];
                    dialog.dismiss();
                    render();
                })
                .setNegativeButton("Close", null)
                .show();
    }

    private String describe(Transfer t) {
        String size = Server.size(t.size);
        switch (t.state) {
            case WAITING:
                return "Waiting, " + size;
            case PREPARING:
                return "Checking file, " + t.percent() + "%";
            case MOVING: {
                if (t.connections.isEmpty()) return "Waiting its turn, " + t.percent() + "% of " + size;
                String moving = Server.size(t.done.get()) + " of " + size;
                long speed = t.speed();
                return speed == 0 ? moving
                        : moving + ", " + Server.size(speed) + "/s, " + duration((t.size - t.done.get()) / speed) + " left";
            }
            case RETRYING:
                return "Connection lost, retrying. " + t.percent() + "% kept";
            case DONE: {
                long millis = Math.max(1, t.finishedAt - t.startedAt);
                String took = millis < 1000 || t.size < 1 << 20 ? "" : " in " + duration(millis / 1000)
                        + " (" + Server.size(t.size * 1000 / millis) + "/s)";
                return (t.upload ? "Sent " : "Saved ") + size + took;
            }
            case FAILED:
                return t.error + ". Tap to retry.";
            default:
                return "Cancelled. Tap to retry.";
        }
    }

    private void bind(Row row, Entry e) {
        row.kind(e.name, e.folder);
        row.tick(selected.containsKey(e.path));
        row.title.setText(e.name);
        String when = e.modified <= 0 ? "" : DateUtils.getRelativeTimeSpanString(
                e.modified * 1000, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS).toString();
        String detail = e.folder ? "Folder" : Server.size(e.size) + (when.isEmpty() ? "" : ", " + when);
        Transfer running = null;
        for (Transfer t : TransferService.queue) {
            if (!t.upload && !t.finished() && t.remote.equals(e.path)) running = t;
        }
        boolean saved = !e.folder && Saved.has(this, e);
        row.detail.setText(Objects.nonNull(running) ? describe(running) : saved ? detail + ", on phone" : detail);
        row.detail.setTextColor(getColor(R.color.muted));
        row.progress(Objects.nonNull(running) ? running.percent() : 0, getColor(R.color.down_fill));
        row.priority.setVisibility(View.GONE);
        row.action.setText(selecting ? "" : e.folder ? "›" : Objects.nonNull(running) ? "…" : saved ? "✓" : "↓");
        row.action.setTextColor(getColor(R.color.down));
        row.action.setContentDescription(null);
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
            view(t.uri);
        } else if (!t.finished()) {
            choosePriority(t);
        }
    }

    private void tap(Entry e) {
        if (selecting) {
            if (Objects.isNull(selected.remove(e.path))) selected.put(e.path, e);
        } else if (e.folder) {
            open(e.path);
        } else {
            Uri copy = Saved.copyOf(this, e);
            if (Objects.nonNull(copy)) view(copy);
            else queue(e, "");
        }
    }

    private void view(Uri uri) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW)
                    .setDataAndType(uri, getContentResolver().getType(uri))
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
        } catch (ActivityNotFoundException e) {
            toast("No app can open this file. It is in Downloads.");
        }
    }

    private void share(Transfer t) {
        if (t.upload || t.state != Transfer.State.DONE) return;
        startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND)
                .setType(getContentResolver().getType(t.uri))
                .putExtra(Intent.EXTRA_STREAM, t.uri)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), t.name));
    }

    private void open(String path) {
        folder = path;
        selecting = false;
        selected.clear();
        entries.clear();
        shown.clear();
        filter.setText("");
        refresh();
    }

    private void up() {
        open(folder.substring(0, folder.lastIndexOf('/', folder.length() - 2) + 1));
    }

    private void stopSelecting() {
        selecting = false;
        selected.clear();
        render();
    }

    private void queue(Entry e, String dir) {
        for (Transfer t : TransferService.queue) {
            if (!t.upload && !t.finished() && t.remote.equals(e.path)) return;
        }
        Transfer t = Transfer.download(e.path, e.name, e.size);
        t.dir = dir;
        TransferService.queue.add(t);
        TransferService.wake(this);
    }

    private List<Entry> freshFiles() {
        List<Entry> fresh = new ArrayList<>();
        for (Entry e : shown) {
            if (!e.folder && !Saved.has(this, e)) fresh.add(e);
        }
        return fresh;
    }

    /** The bottom button on the Mac tab: the selection, or else whatever is not on the phone yet. */
    private void download() {
        List<Entry> wanted = new ArrayList<>(selected.values());
        if (!selecting) {
            List<Entry> fresh = freshFiles();
            long files = shown.stream().filter(e -> !e.folder).count();
            // "Download all" covers folders too; "Download N new" only sends the new files.
            wanted = fresh.isEmpty() || fresh.size() == files ? new ArrayList<>(shown) : fresh;
        }
        for (Entry e : wanted) {
            if (e.folder) downloadFolder(e);
            else queue(e, "");
        }
        show(false);
    }

    private void downloadFolder(Entry top) {
        Server server = Server.load(this);
        int request = folderGeneration;
        new Thread(() -> {
            try {
                collect(server, top.path, top.name, request);
            } catch (IOException | JSONException e) {
                main.post(() -> {
                    if (request == folderGeneration) toast("Couldn't read the folder " + top.name);
                });
            }
        }).start();
    }

    private void collect(Server server, String path, String dir, int request) throws IOException, JSONException {
        for (Entry e : MacFiles.list(server, path).entries) {
            if (request != folderGeneration) return;
            if (e.folder) collect(server, e.path, dir + "/" + e.name, request);
            else main.post(() -> {
                if (request == folderGeneration) queue(e, dir);
            });
        }
    }

    private int sort() {
        return Server.prefs(this).getInt("sort", 0);
    }

    private void arrange() {
        String wanted = filter.getText().toString().toLowerCase(Locale.ROOT);
        Comparator<Entry> order = sort() == 1 ? Comparator.comparing(e -> e.name.toLowerCase(Locale.ROOT))
                : sort() == 2 ? Comparator.comparingLong(e -> -e.size)
                : Comparator.comparingLong(e -> -e.modified);
        shown.clear();
        for (Entry e : entries) {
            if (e.name.toLowerCase(Locale.ROOT).contains(wanted)) shown.add(e);
        }
        shown.sort(Comparator.<Entry, Boolean>comparing(e -> !e.folder).thenComparing(order));
    }

    private void use(String address) {
        Server.saveAddress(this, address);
        setDisconnected(false);
        finder.stop();
        searching = false;
        connected = false;
        sharedFolder = "";
        refreshing = false;
        clips.clear();
        // Whatever failed against the old address or password gets another go.
        for (Transfer t : TransferService.queue) {
            if (t.state == Transfer.State.FAILED) {
                t.reset();
                TransferService.wake(this);
            }
        }
        open("/");
        render();
    }

    /** Stops all traffic to the Mac until the user connects again or sends something. */
    private void disconnect() {
        setDisconnected(true);
        for (Transfer t : TransferService.queue) t.cancel();
        finder.stop();
        searching = false;
        connected = false;
        locked = false;
        refreshing = false;
        generation++;
        folderGeneration++;
        sharedFolder = "";
        problem = "";
        free = "";
        selecting = false;
        selected.clear();
        entries.clear();
        shown.clear();
        clips.clear();
        folder = "/";
        filter.setText("");
        render();
    }

    private void disconnect(boolean stopServer) {
        if (!stopServer) {
            disconnect();
            return;
        }
        Server server = Server.load(this);
        new Thread(() -> {
            boolean stopped = server.isSet() && server.stop();
            main.post(() -> {
                if (!stopped) toast("Couldn't stop the Mac server");
                disconnect();
            });
        }).start();
    }

    private void setDisconnected(boolean value) {
        disconnected = value;
        Server.setDisconnected(this, value);
    }

    /** Looks for the Mac by its announcement first, then by knocking on every address on this Wi-Fi. */
    private void find() {
        if (disconnected || searching) return;
        searching = true;
        searched = true;
        int request = ++searchGeneration;
        finder.start(address -> found(request, address), () -> new Thread(() -> {
            String address = Scanner.find(PORT);
            main.post(() -> found(request, address));
        }).start());
    }

    private void found(int request, String address) {
        if (request != searchGeneration || !searching) return;
        searching = false;
        if (Objects.nonNull(address) && !connected) use(address);
        else render();
    }

    /** Fills the clipboard card; an empty index hides it. Rows are only rebuilt when the index changes. */
    private void showClips(List<MacFiles.Clip> items) {
        boolean same = clips.size() == items.size();
        for (int i = 0; same && i < items.size(); i++) {
            same = clips.get(i).key().equals(items.get(i).key());
        }
        if (!same) {
            clips.clear();
            clips.addAll(items);
            clipRows.removeAllViews();
            for (MacFiles.Clip clip : clips) clipRows.addView(clipRow(clip));
            clipScroll.setLayoutParams(new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    clips.size() > 4 ? dp(144) : ViewGroup.LayoutParams.WRAP_CONTENT));
        }
        clipCard.setVisibility(showingMac && !clips.isEmpty() ? View.VISIBLE : View.GONE);
    }

    private View clipRow(MacFiles.Clip clip) {
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setMinimumHeight(dp(44));
        row.setPadding(0, dp(3), 0, dp(3));
        row.setBackground(Ui.rounded(this, Color.TRANSPARENT, 10));
        TextView preview = Ui.text(this, 13, R.color.ink);
        preview.setText(clip.preview.isEmpty() ? clip.file : clip.preview);
        preview.setMaxLines(1);
        preview.setEllipsize(TextUtils.TruncateAt.END);
        row.addView(preview, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        TextView when = Ui.text(this, 11, R.color.muted);
        when.setText(DateUtils.getRelativeTimeSpanString(clip.at * 1000,
                System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS));
        when.setPadding(dp(8), 0, 0, 0);
        row.addView(when);
        if (Objects.nonNull(clip.link)) {
            TextView open = Ui.text(this, 12, R.color.down);
            open.setText("Open");
            open.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
            open.setPadding(dp(12), dp(10), dp(6), dp(10));
            open.setOnClickListener(v -> openLink(clip.link));
            row.addView(open);
        }
        row.setOnClickListener(v -> copyClip(clip));
        return row;
    }

    /** Copies one history item to the phone clipboard. */
    private void copyClip(MacFiles.Clip clip) {
        Server server = Server.load(this);
        new Thread(() -> {
            String text;
            try {
                text = MacFiles.clipText(server, clip.file);
            } catch (IOException e) {
                main.post(() -> toast("Couldn't read that item"));
                return;
            }
            main.post(() -> {
                getSystemService(ClipboardManager.class)
                        .setPrimaryClip(ClipData.newPlainText("dropx", text));
                toast("Copied to clipboard");
            });
        }).start();
    }

    /** The newest item lands on the clipboard once; later refreshes leave it alone. */
    private void offerClip(String key, String text) {
        Server.prefs(this).edit().putString("clipSeen", key).apply();
        getSystemService(ClipboardManager.class)
                .setPrimaryClip(ClipData.newPlainText("dropx", text));
        toast("Text from your Mac copied to the clipboard");
    }

    private void openLink(String link) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(link)));
        } catch (ActivityNotFoundException e) {
            toast("No app can open that link");
        }
    }

    private void refresh() {
        if (disconnected) return;
        Server server = Server.load(this);
        if (!server.isSet() || refreshing) return;
        refreshing = true;
        int request = ++generation;
        String path = folder;
        boolean wantsName = sharedFolder.isEmpty();
        new Thread(() -> {
            MacFiles.Listing listing = null;
            List<MacFiles.Clip> history = new ArrayList<>();
            String copyKey = "";
            String copyText = "";
            String trouble = "";
            boolean reached = true;
            boolean refused = false;
            try {
                listing = MacFiles.list(server, path);
            } catch (MacFiles.Refused e) {
                trouble = e.getMessage();
                refused = true;
            } catch (IOException | JSONException | RuntimeException e) {
                reached = false;
                trouble = "Can't reach your Mac. It may have stopped after being idle: run dropx start. Both need the same Wi-Fi.";
            }
            if (reached) {
                try {
                    history = MacFiles.clips(server);
                    if (!history.isEmpty()
                            && !history.get(0).key().equals(Server.prefs(this).getString("clipSeen", ""))) {
                        String text = MacFiles.clipText(server, history.get(0).file);
                        if (!text.isEmpty()) {
                            copyKey = history.get(0).key();
                            copyText = text;
                        } else {
                            // Nothing to copy, but do not fetch the same empty item on every refresh.
                            Server.prefs(this).edit().putString("clipSeen", history.get(0).key()).apply();
                        }
                    }
                } catch (IOException | JSONException | RuntimeException e) {
                    history = new ArrayList<>();
                }
            }
            String name = wantsName && Objects.nonNull(listing) ? MacFiles.sharedFolder(server) : "";
            MacFiles.Listing result = listing;
            List<MacFiles.Clip> fromMac = history;
            String seen = copyKey;
            String copied = copyText;
            String message = trouble;
            boolean ok = reached;
            boolean denied = refused;
            main.post(() -> {
                if (request != generation || disconnected) return;
                refreshing = false;
                if (!path.equals(folder)) {
                    refresh();
                    return;
                }
                connected = ok;
                locked = denied;
                problem = message;
                if (!name.isEmpty()) sharedFolder = name;
                entries.clear();
                if (Objects.nonNull(result)) {
                    entries.addAll(result.entries);
                    free = result.free;
                }
                arrange();
                if (!ok && !searched) find();
                showClips(fromMac);
                if (!copied.isEmpty()) offerClip(seen, copied);
                render();
            });
        }).start();
    }

    private void handleShare(Intent intent) {
        String action = intent.getAction();
        if (!Intent.ACTION_SEND.equals(action) && !Intent.ACTION_SEND_MULTIPLE.equals(action)) return;
        setIntent(new Intent(this, MainActivity.class));
        List<Uri> uris = TransferService.urisFrom(intent);
        CharSequence text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT);
        if (!uris.isEmpty()) send(uris);
        else if (Objects.nonNull(text)) sendText(text);
    }

    private void sendClipboard() {
        ClipData clip = getSystemService(ClipboardManager.class).getPrimaryClip();
        CharSequence text = Objects.isNull(clip) || clip.getItemCount() == 0 ? null
                : clip.getItemAt(0).coerceToText(this);
        if (Objects.isNull(text) || text.length() == 0) toast("The clipboard is empty");
        else sendText(text);
    }

    /** Text and links go straight to the Mac's clipboard inbox. */
    private void sendText(CharSequence text) {
        Server server = Server.load(this);
        setDisconnected(false);
        show(false);
        new Thread(() -> {
            boolean sent = server.putClip(text.toString());
            main.post(() -> toast(sent ? "Text sent to your Mac" : "Couldn't send the text to your Mac"));
        }).start();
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
            if (!uris.isEmpty()) setDisconnected(false);
            TransferService.upload(this, uris);
            show(false);
        } catch (SecurityException e) {
            toast("Not allowed to read that file");
        }
    }

    private LinearLayout column() {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        return l;
    }

    private int dp(int v) {
        return Ui.dp(this, v);
    }

    private void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_SHORT).show();
    }
}
