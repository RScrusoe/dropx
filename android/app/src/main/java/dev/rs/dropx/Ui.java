package dev.rs.dropx;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.view.Gravity;
import android.widget.TextView;

final class Ui {
    private Ui() {
    }

    static int dp(Context c, int v) {
        return Math.round(v * c.getResources().getDisplayMetrics().density);
    }

    static TextView text(Context c, int sp, int color) {
        TextView t = new TextView(c);
        t.setTextSize(sp);
        t.setTextColor(c.getColor(color));
        return t;
    }

    static TextView button(Context c, String label, int color, int fill) {
        TextView t = text(c, 14, color);
        t.setText(label);
        t.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        t.setGravity(Gravity.CENTER);
        t.setPadding(dp(c, 14), 0, dp(c, 14), 0);
        t.setBackground(pill(c, c.getColor(fill)));
        return t;
    }

    static RippleDrawable pill(Context c, int color) {
        return rounded(c, color, 28);
    }

    static RippleDrawable rounded(Context c, int color, int radiusDp) {
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(color);
        shape.setCornerRadius(dp(c, radiusDp));
        return new RippleDrawable(ColorStateList.valueOf(0x33888888), shape, null);
    }
}
