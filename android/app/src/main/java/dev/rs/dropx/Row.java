package dev.rs.dropx;

import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.ClipDrawable;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.Locale;
import java.util.Objects;

/** A file line whose background is its own progress bar. */
final class Row extends LinearLayout {
    final TextView title;
    final TextView detail;
    final TextView priority;
    final TextView action;
    private final TextView badge;
    private final GradientDrawable tile = new GradientDrawable();
    private final ColorDrawable selection = new ColorDrawable();
    private final ColorDrawable fill = new ColorDrawable();
    private final ClipDrawable progress = new ClipDrawable(fill, Gravity.LEFT, ClipDrawable.HORIZONTAL);

    Row(Context context) {
        super(context);
        setGravity(Gravity.CENTER_VERTICAL);
        setMinimumHeight(Ui.dp(context, 68));
        setPadding(Ui.dp(context, 16), Ui.dp(context, 10), Ui.dp(context, 8), Ui.dp(context, 10));
        setBackground(new LayerDrawable(new Drawable[]{selection, progress}));

        badge = Ui.text(context, 11, R.color.ink);
        badge.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        badge.setGravity(Gravity.CENTER);
        tile.setCornerRadius(Ui.dp(context, 10));
        badge.setBackground(tile);
        LayoutParams square = new LayoutParams(Ui.dp(context, 42), Ui.dp(context, 42));
        square.setMarginEnd(Ui.dp(context, 14));
        addView(badge, square);

        LinearLayout words = new LinearLayout(context);
        words.setOrientation(VERTICAL);
        title = Ui.text(context, 16, R.color.ink);
        title.setSingleLine(true);
        title.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        detail = Ui.text(context, 13, R.color.muted);
        detail.setFontFeatureSettings("tnum");
        detail.setMaxLines(2);
        detail.setEllipsize(TextUtils.TruncateAt.END);
        words.addView(title);
        words.addView(detail);
        addView(words, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));

        priority = Ui.text(context, 18, R.color.muted);
        priority.setGravity(Gravity.CENTER);
        priority.setFocusable(false);
        priority.setVisibility(GONE);
        addView(priority, new LayoutParams(Ui.dp(context, 48), Ui.dp(context, 48)));

        action = Ui.text(context, 20, R.color.muted);
        action.setGravity(Gravity.CENTER);
        action.setFocusable(false);
        addView(action, new LayoutParams(Ui.dp(context, 48), Ui.dp(context, 48)));
    }

    /** Colours the tile by kind of file, so a list can be scanned without reading names. */
    void kind(String name, boolean folder) {
        String extension = name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
        if (extension.equals(name) || extension.length() > 4) extension = "file";
        int color;
        if (folder) color = R.color.kind_folder;
        else if (extension.matches("jpe?g|png|gif|webp|heic|svg")) color = R.color.kind_image;
        else if (extension.matches("mp4|mkv|mov|webm|avi|3gp")) color = R.color.kind_video;
        else if (extension.matches("mp3|m4a|wav|flac|ogg|opus")) color = R.color.kind_audio;
        else if (extension.matches("pdf|docx?|xlsx?|pptx?|txt|md|csv")) color = R.color.kind_document;
        else color = R.color.kind_other;
        int ink = getContext().getColor(color);
        badge.setText(folder ? "" : extension.toUpperCase(Locale.ROOT));
        badge.setTextSize(11);
        Drawable icon = folder ? getContext().getDrawable(R.drawable.ic_folder) : null;
        if (Objects.nonNull(icon)) icon.setTint(ink);
        badge.setForeground(icon);
        badge.setForegroundGravity(Gravity.CENTER);
        badge.setTextColor(ink);
        tile.setColor((ink & 0x00FFFFFF) | 0x26000000);
    }

    void tick(boolean selected) {
        if (selected) {
            badge.setForeground(null);
            badge.setText("✓");
            badge.setTextSize(20);
        }
        selection.setColor(selected ? getContext().getColor(R.color.down_fill) : 0);
    }

    void progress(int percent, int color) {
        // A translucent wash, so a running transfer never looks like a selected row.
        fill.setColor((color & 0x00FFFFFF) | 0x59000000);
        progress.setLevel(percent * 100);
    }
}
