package dev.nerve.android;

import android.graphics.Insets;
import android.os.Build;
import android.view.View;
import android.view.WindowInsets;
import com.journeyapps.barcodescanner.CaptureActivity;
import com.journeyapps.barcodescanner.DecoratedBarcodeView;

/** The camera, looking for a QR code. The base class asks for the permission. */
public class ScanActivity extends CaptureActivity {
    @Override
    protected DecoratedBarcodeView initializeContent() {
        setContentView(R.layout.scan);
        findViewById(R.id.scan_close).setOnClickListener(view -> finish());
        View bar = findViewById(R.id.scan_bar);
        int gap = bar.getPaddingTop();
        bar.setOnApplyWindowInsetsListener((view, insets) -> {
            view.setPadding(view.getPaddingLeft(), gap + top(insets),
                    view.getPaddingRight(), view.getPaddingBottom());
            return insets;
        });
        return findViewById(R.id.scan_view);
    }

    @SuppressWarnings("deprecation")
    private static int top(WindowInsets insets) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return insets.getSystemWindowInsetTop();
        Insets bars = insets.getInsets(
                WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
        return bars.top;
    }
}
