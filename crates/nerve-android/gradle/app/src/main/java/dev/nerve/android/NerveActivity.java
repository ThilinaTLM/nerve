package dev.nerve.android;

import android.Manifest;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.util.Log;
import com.google.zxing.client.android.Intents;
import dev.gpui.mobile.GpuiActivity;

/**
 * The app's main screen. GPUI draws it; this class does what only an activity can. Rust calls
 * the methods without a modifier, from a thread of its own.
 */
public class NerveActivity extends GpuiActivity {
    private static final int SCAN = 0x5ca;
    private static final int NOTIFICATIONS = 0x5cb;
    private static final int MICROPHONE = 0x5cc;
    private static final String ASKED = "asked-for-notifications";

    /** The scanner closed; {@code code} is empty when it read nothing. */
    private static native void nativeScanned(String code, boolean noCamera);

    /** The answer to {@link #askForMicrophone}. */
    private static native void nativeMicrophone(boolean allowed);

    /** The user tapped the notification with this tag. */
    private static native void nativeTapped(String tag);

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        // Opened again from the recent apps, the activity still has the intent of a tap.
        boolean again = (getIntent().getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0;
        if (state == null && !again) followTap(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        followTap(intent);
    }

    private static void followTap(Intent intent) {
        String tag = intent.getStringExtra(Notifications.TAG);
        if (tag != null) nativeTapped(tag);
    }

    /**
     * Rust handles Back. This is for a press before it runs: finishing the activity would end
     * GPUI, which cannot start twice in one process.
     */
    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        moveTaskToBack(true);
    }

    void leave() {
        runOnUiThread(() -> moveTaskToBack(true));
    }

    @Override
    @SuppressWarnings("deprecation")
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != SCAN) return;
        String code = data == null ? null : data.getStringExtra(Intents.Scan.RESULT);
        boolean noCamera = data != null
                && data.getBooleanExtra(Intents.Scan.MISSING_CAMERA_PERMISSION, false);
        nativeScanned(code == null ? "" : code, noCamera);
    }

    void openUrl(String url) {
        Intent view = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
        runOnUiThread(() -> {
            try {
                startActivity(view);
            } catch (ActivityNotFoundException e) {
                Log.w("nerve", "no app opens " + url);
            }
        });
    }

    /** Ends the process and starts the app again, for another server. */
    void restart() {
        Notifications.manager(this).cancelAll();
        startActivity(Intent.makeRestartActivityTask(getComponentName()));
        Runtime.getRuntime().exit(0);
    }

    @SuppressWarnings("deprecation")
    void scan() {
        Intent scan = new Intent(this, ScanActivity.class)
                .setAction(Intents.Scan.ACTION)
                .putExtra(Intents.Scan.FORMATS, Intents.Scan.QR_CODE_MODE)
                .putExtra(Intents.Scan.MODE, Intents.Scan.QR_CODE_MODE)
                .putExtra(Intents.Scan.BEEP_ENABLED, false)
                .putExtra(Intents.Scan.ORIENTATION_LOCKED, false);
        runOnUiThread(() -> startActivityForResult(scan, SCAN));
    }

    void showUrgent(String tag, String title, String body) {
        Notifications.show(this, true, tag, title, body);
    }

    void showFinished(String tag, String title, String body) {
        Notifications.show(this, false, tag, title, body);
    }

    void withdraw(String tag) {
        Notifications.withdraw(this, tag);
    }

    boolean notificationsAllowed() {
        return Notifications.manager(this).areNotificationsEnabled();
    }

    /** Asks once. Before Android 13 there is nothing to ask. */
    void askForNotifications() {
        SharedPreferences asked = getPreferences(MODE_PRIVATE);
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU
                || notificationsAllowed() || asked.getBoolean(ASKED, false)) return;
        asked.edit().putBoolean(ASKED, true).apply();
        runOnUiThread(() -> requestPermissions(
                new String[] {Manifest.permission.POST_NOTIFICATIONS}, NOTIFICATIONS));
    }

    void manageNotifications() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !notificationsAllowed()
                && !getPreferences(MODE_PRIVATE).getBoolean(ASKED, false)) {
            askForNotifications();
            return;
        }
        Intent settings = new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                .putExtra(Settings.EXTRA_APP_PACKAGE, getPackageName());
        runOnUiThread(() -> startActivity(settings));
    }

    /** Asks if needed. After repeated refusals Android answers no without showing a dialog. */
    void askForMicrophone() {
        runOnUiThread(() -> {
            if (microphoneAllowed()) {
                nativeMicrophone(true);
            } else {
                requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, MICROPHONE);
            }
        });
    }

    private boolean microphoneAllowed() {
        return checkSelfPermission(Manifest.permission.RECORD_AUDIO)
                == PackageManager.PERMISSION_GRANTED;
    }

    @Override
    public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(request, permissions, results);
        if (request == MICROPHONE) nativeMicrophone(microphoneAllowed());
    }

    void useDarkSplash() {
        useSplash(R.style.NerveSplash);
    }

    void useLightSplash() {
        useSplash(R.style.NerveSplash_Light);
    }

    /** The splash screen of the next start. Android draws it before the app knows its theme. */
    private void useSplash(int theme) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return;
        runOnUiThread(() -> getSplashScreen().setSplashScreenTheme(theme));
    }
}
