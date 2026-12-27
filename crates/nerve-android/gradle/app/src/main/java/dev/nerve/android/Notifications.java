package dev.nerve.android;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;

/** One notification per conversation, named by its tag. */
final class Notifications {
    /** Extra of the intent that a tap sends to the activity. */
    static final String TAG = "dev.nerve.android.TAG";

    private static final String URGENT = "needs-you";
    private static final String FINISHED = "finished";
    private static final int ID = 1;

    private Notifications() {}

    static void show(Context context, boolean urgent, String tag, String title, String body) {
        NotificationManager manager = manager(context);
        // Creating a channel again keeps what the user chose for it.
        manager.createNotificationChannel(channel(context, URGENT, R.string.channel_needs_you));
        manager.createNotificationChannel(channel(context, FINISHED, R.string.channel_finished));
        Intent open = new Intent(context, NerveActivity.class)
                .setAction(Intent.ACTION_VIEW)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                .putExtra(TAG, tag);
        // The tag's hash tells the intents apart: extras alone do not.
        PendingIntent tap = PendingIntent.getActivity(context, tag.hashCode(), open,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        manager.notify(tag, ID, new Notification.Builder(context, urgent ? URGENT : FINISHED)
                .setSmallIcon(R.drawable.ic_notification)
                .setColor(context.getColor(R.color.nerve_accent))
                .setContentTitle(title)
                .setContentText(body)
                .setStyle(new Notification.BigTextStyle().bigText(body))
                .setContentIntent(tap)
                .setAutoCancel(true)
                // A locked phone shows that Nerve has news, not what it is.
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .build());
    }

    static NotificationManager manager(Context context) {
        return context.getSystemService(NotificationManager.class);
    }

    static void withdraw(Context context, String tag) {
        manager(context).cancel(tag, ID);
    }

    private static NotificationChannel channel(Context context, String id, int name) {
        return new NotificationChannel(
                id, context.getString(name), NotificationManager.IMPORTANCE_HIGH);
    }
}
