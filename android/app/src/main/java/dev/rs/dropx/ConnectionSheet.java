package dev.rs.dropx;

import android.app.Activity;
import android.app.AlertDialog;
import android.text.InputType;
import android.view.Gravity;
import android.view.ViewGroup;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.List;

/** Manual address and password entry, recent addresses, and a way to search again. */
final class ConnectionSheet {
    interface Listener {
        void connect(String address);

        void search();

        void disconnect(boolean stopServer);
    }

    private ConnectionSheet() {
    }

    static void show(Activity activity, boolean connected, Listener listener) {
        LinearLayout form = new LinearLayout(activity);
        form.setOrientation(LinearLayout.VERTICAL);
        form.setPadding(Ui.dp(activity, 20), Ui.dp(activity, 12), Ui.dp(activity, 20), 0);

        TextView search = Ui.button(activity, "Find my Mac automatically", R.color.up, R.color.up_fill);
        form.addView(search, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(activity, 48)));

        TextView hint = Ui.text(activity, 13, R.color.muted);
        hint.setText("Or type the address that dropx start printed on your Mac.");
        hint.setPadding(0, Ui.dp(activity, 16), 0, 0);
        form.addView(hint);

        EditText address = field(activity, "192.168.0.7:3923", InputType.TYPE_TEXT_VARIATION_URI);
        address.setText(Server.address(activity));
        EditText password = field(activity, "Password, only if you set one",
                InputType.TYPE_TEXT_VARIATION_PASSWORD);
        password.setText(Server.prefs(activity).getString("key", ""));
        form.addView(address);
        form.addView(password);

        List<String> recent = Server.recentAddresses(activity);
        recent.remove(Server.address(activity));
        for (String a : recent) {
            TextView choice = Ui.text(activity, 16, R.color.up);
            choice.setText("Recent: " + a);
            choice.setGravity(Gravity.CENTER_VERTICAL);
            choice.setOnClickListener(v -> address.setText(a));
            form.addView(choice,
                    new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(activity, 44)));
        }

        ScrollView scroll = new ScrollView(activity);
        scroll.addView(form);
        AlertDialog dialog = new AlertDialog.Builder(activity)
                .setTitle("Connect to your Mac")
                .setView(scroll)
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Connect", (d, w) -> {
                    savePassword(activity, password);
                    listener.connect(address.getText().toString());
                })
                .create();
        search.setOnClickListener(v -> {
            savePassword(activity, password);
            dialog.dismiss();
            listener.search();
        });
        if (connected) disconnectButtons(activity, form, dialog, listener);
        dialog.show();
    }

    private static void disconnectButtons(Activity activity, LinearLayout form, AlertDialog dialog,
                                          Listener listener) {
        TextView disconnect = Ui.button(activity, "Disconnect", R.color.ink, R.color.rule);
        disconnect.setOnClickListener(v -> {
            dialog.dismiss();
            listener.disconnect(false);
        });
        LinearLayout.LayoutParams gap = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(activity, 48));
        gap.topMargin = Ui.dp(activity, 16);
        form.addView(disconnect, gap);

        TextView stop = Ui.button(activity, "Disconnect and stop the Mac server", R.color.fail, R.color.rule);
        stop.setOnClickListener(v -> {
            dialog.dismiss();
            listener.disconnect(true);
        });
        LinearLayout.LayoutParams below = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(activity, 48));
        below.topMargin = Ui.dp(activity, 8);
        below.bottomMargin = Ui.dp(activity, 12);
        form.addView(stop, below);
    }

    private static void savePassword(Activity activity, EditText password) {
        Server.prefs(activity).edit().putString("key", password.getText().toString()).apply();
    }

    private static EditText field(Activity activity, String hint, int variation) {
        EditText e = new EditText(activity);
        e.setHint(hint);
        e.setSingleLine(true);
        e.setTextSize(16);
        e.setInputType(InputType.TYPE_CLASS_TEXT | variation);
        e.setBackground(Ui.pill(activity, activity.getColor(R.color.rule)));
        e.setPadding(Ui.dp(activity, 16), Ui.dp(activity, 10), Ui.dp(activity, 16), Ui.dp(activity, 10));
        LinearLayout.LayoutParams gap = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        gap.topMargin = Ui.dp(activity, 8);
        e.setLayoutParams(gap);
        return e;
    }
}
