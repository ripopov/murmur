package dev.gpui.mobile;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Intent;

/** Native notification bridge for the GPUI mobile notifications package. */
public final class GpuiNotifications {
    public static void show(Activity activity, int id, String title, String body, String channel,
            String name, String description, int importance, String payload) {
        activity.runOnUiThread(() -> {
            NotificationManager manager = activity.getSystemService(NotificationManager.class);
            if (activity.hasWindowFocus() || !manager.areNotificationsEnabled()) return;
            manager.createNotificationChannel(new NotificationChannel(channel, name,
                NotificationManager.IMPORTANCE_DEFAULT));
            Intent open = new Intent(activity, activity.getClass())
                .setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
            PendingIntent tap = PendingIntent.getActivity(activity, 0, open, PendingIntent.FLAG_IMMUTABLE);
            manager.notify(id, new Notification.Builder(activity, channel)
                .setContentTitle(title).setContentText(body).setSmallIcon(android.R.drawable.stat_notify_chat)
                .setVisibility(Notification.VISIBILITY_PRIVATE).setContentIntent(tap)
                .setAutoCancel(true).build());
        });
    }
}
