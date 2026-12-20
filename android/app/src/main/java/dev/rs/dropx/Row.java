package dev.rs.dropx;

import android.content.Context;
import android.graphics.drawable.ClipDrawable;
import android.graphics.drawable.ColorDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.widget.LinearLayout;
import android.widget.TextView;

/** A file line whose background is its own progress bar. */
final class Row extends LinearLayout {
    final TextView arrow;
    final TextView title;
    final TextView detail;
    final TextView action;
    private final ColorDrawable fill = new ColorDrawable();
    private final ClipDrawable progress = new ClipDrawable(fill, Gravity.LEFT, ClipDrawable.HORIZONTAL);

    Row(Context context) {
        super(context);
        setGravity(Gravity.CENTER_VERTICAL);
        setMinimumHeight(Ui.dp(context, 68));
        setPadding(Ui.dp(context, 20), Ui.dp(context, 10), Ui.dp(context, 8), Ui.dp(context, 10));
        setBackground(progress);

        arrow = Ui.text(context, 22, R.color.ink);
        addView(arrow, new LayoutParams(Ui.dp(context, 32), LayoutParams.WRAP_CONTENT));

        LinearLayout words = new LinearLayout(context);
        words.setOrientation(VERTICAL);
        title = Ui.text(context, 16, R.color.ink);
        title.setSingleLine(true);
        title.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        detail = Ui.text(context, 13, R.color.muted);
        detail.setFontFeatureSettings("tnum");
        words.addView(title);
        words.addView(detail);
        addView(words, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));

        action = Ui.text(context, 20, R.color.muted);
        action.setGravity(Gravity.CENTER);
        addView(action, new LayoutParams(Ui.dp(context, 48), Ui.dp(context, 48)));
    }

    void progress(int percent, int color) {
        fill.setColor(color);
        progress.setLevel(percent * 100);
    }
}
