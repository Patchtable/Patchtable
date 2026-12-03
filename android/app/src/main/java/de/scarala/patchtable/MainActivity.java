package de.scarala.patchtable;

import android.content.ClipData;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.util.Log;
import android.webkit.MimeTypeMap;

import androidx.activity.result.ActivityResultLauncher;
import androidx.activity.result.contract.ActivityResultContracts;
import androidx.annotation.Keep;
import androidx.core.content.FileProvider;
import androidx.core.content.IntentCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.core.view.WindowInsetsControllerCompat;

import com.google.androidgamesdk.GameActivity;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Patchtable on Android: GameActivity (on-screen keyboard) with the Rust library libpt_android.so.
 * <p>
 * Files from outside (intent "Open with …", "Share", system picker) are copied here into the folder files/inbox/;
 * the Rust side (pt_app::android) picks them up there. The Rust side calls pickFile() and shareFile() via JNI.
 */
public class MainActivity extends GameActivity {
    private static final String TAG = "Patchtable";
    /** Upper limit for a file taken over from outside (like MAX_FILE in the file format). */
    private static final long MAX_COPY_BYTES = 1L << 30;

    static {
        System.loadLibrary("pt_android");
    }

    private final ExecutorService io = Executors.newSingleThreadExecutor();

    private final ActivityResultLauncher<Intent> pickFileLauncher = registerForActivityResult(
            new ActivityResultContracts.StartActivityForResult(),
            result -> {
                if (result.getResultCode() == RESULT_OK && result.getData() != null && result.getData().getData() != null) {
                    copyToInbox(result.getData().getData());
                }
            }
    );

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        hideSystemUi();
        // After a restart by the system (savedInstanceState != null) do not evaluate the old intent again.
        if (savedInstanceState == null) handleIntent(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        handleIntent(intent);
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) hideSystemUi();
    }

    @Override
    protected void onDestroy() {
        io.shutdown();
        super.onDestroy();
    }

    /** Always fullscreen (immersive): status bar and navigation bar hidden, briefly visible by swiping from the edge. */
    private void hideSystemUi() {
        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
        WindowInsetsControllerCompat c = WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView());
        c.hide(WindowInsetsCompat.Type.systemBars());
        c.setSystemBarsBehavior(WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
    }

    // ------------------------------------------------------------------------------------------ Eingang
    private File inbox() {
        File d = new File(getFilesDir(), "inbox");
        //noinspection ResultOfMethodCallIgnored
        d.mkdirs();
        return d;
    }

    private void handleIntent(Intent intent) {
        if (intent == null) return;
        String action = intent.getAction();
        if (action == null) return;
        final Uri uri = switch (action) {
            case Intent.ACTION_SEND -> IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri.class);
            case Intent.ACTION_VIEW -> intent.getData();
            default -> null;
        };
        if (uri == null) return;
        if ("patchtable".equalsIgnoreCase(uri.getScheme())) {
            writeLink(uri.toString());
        } else {
            copyToInbox(uri);
        }
        // do not evaluate again (rotating, returning)
        intent.setData(null);
        intent.setAction(Intent.ACTION_MAIN);
    }

    /** Store a link as a file (one line); the Rust side checks it strictly (only open, lesson, join). */
    private void writeLink(final String link) {
        io.execute(() -> {
            try {
                File part = new File(inbox(), "link-" + System.nanoTime() + ".link.part");
                try (OutputStream out = Files.newOutputStream(part.toPath())) {
                    out.write(link.getBytes(StandardCharsets.UTF_8));
                }
                finish(part);
            } catch (Exception e) {
                Log.w(TAG, "Link nicht abgelegt", e);
            }
        });
    }

    /** Copy the content of a content:// or file:// URI into the inbox folder (first .part, then rename). */
    private void copyToInbox(final Uri uri) {
        io.execute(() -> {
            // file:// has only one target: the app's own private files (settings, token …) – never take them over.
            // (The app cannot read foreign storage locations anyway; legitimate files arrive as content://.)
            if ("file".equalsIgnoreCase(uri.getScheme())) {
                String path = uri.getPath();
                try {
                    if (path == null || underDataDir(new File(path).getCanonicalFile())) {
                        Log.w(TAG, "file:// auf eigene Daten abgelehnt");
                        return;
                    }
                } catch (Exception e) {
                    Log.w(TAG, "file:// Prüfung fehlgeschlagen", e);
                    return;
                }
            }
            String name = displayName(uri);
            final File part = new File(inbox(), System.nanoTime() + "-" + name + ".part");
            try {
                copyStreamToFile(uri, part);
                finish(part);
            } catch (Exception e) {
                Log.w(TAG, "Datei nicht übernommen: " + uri, e);
                //noinspection ResultOfMethodCallIgnored
                part.delete();
            }
        });
    }

    @SuppressWarnings("ReassignedVariable")
    private void copyStreamToFile(Uri uri, File dest) throws IOException {
        long total = 0;
        try (InputStream in = getContentResolver().openInputStream(uri);
             OutputStream out = Files.newOutputStream(dest.toPath())) {
            if (in == null) throw new IOException("Stream nicht öffenbar");
            byte[] buf = new byte[64 * 1024];
            int n;
            while ((n = in.read(buf)) > 0) {
                total += n;
                // Upper limit like the file format (1 GiB): no filling of memory by endless sources (e.g. file:///dev/zero)
                if (total > MAX_COPY_BYTES) throw new IOException("Datei zu groß");
                out.write(buf, 0, n);
            }
        }
    }

    /** "<name>.part" → "<name>" (atomic; the Rust side ignores .part) */
    private void finish(File part) {
        String n = part.getName();
        File done = new File(part.getParentFile(), n.substring(0, n.length() - ".part".length()));
        if (!part.renameTo(done)) Log.w(TAG, "Umbenennen fehlgeschlagen: " + n);
    }

    /** Display name with a safe extension; without an extension it is derived from the MIME type. */
    @SuppressWarnings("ReassignedVariable")
    private String displayName(Uri uri) {
        String name = null;
        if ("content".equals(uri.getScheme())) {
            try (Cursor c = getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
                if (c != null && c.moveToFirst()) name = c.getString(0);
            } catch (Exception ignored) {
            }
        }
        if (name == null) name = uri.getLastPathSegment();
        if (name == null) name = "datei";
        name = name.replaceAll("[^\\p{L}\\p{N}._ ()-]", "_");
        if (name.startsWith(".")) name = "_" + name;
        if (!name.contains(".")) {
            String type = getContentResolver().getType(uri);
            String ext = type == null ? null : MimeTypeMap.getSingleton().getExtensionFromMimeType(type);
            if (ext == null && type != null && type.contains("patchtable")) ext = "ptbl";
            if (ext != null) name = name + "." + ext;
        }
        return name.length() > 100 ? name.substring(name.length() - 100) : name;
    }

    // ------------------------------------------------------------------------------------------ called by Rust via JNI
    /** System picker for a file; kind = "audio" or "table". Result: pickFileLauncher → inbox folder. */
    @Keep
    @SuppressWarnings("unused")
    public void pickFile(final String kind) {
        runOnUiThread(() -> {
            Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            i.addCategory(Intent.CATEGORY_OPENABLE);
            if ("audio".equals(kind)) {
                i.setType("audio/*");
            } else {
                // .ptbl has no registered MIME type → offer everything
                i.setType("*/*");
            }
            try {
                pickFileLauncher.launch(i);
            } catch (Exception e) {
                Log.w(TAG, "Dateiauswahl nicht verfügbar", e);
            }
        });
    }

    /** Pass a file on via the share menu. Allows only files in the app folders. */
    @Keep
    @SuppressWarnings("unused")
    public void shareFile(final String path) {
        runOnUiThread(() -> {
            try {
                File f = new File(path).getCanonicalFile();
                if (!f.isFile() || !underAppDirs(f)) {
                    Log.w(TAG, "Teilen abgelehnt: " + path);
                    return;
                }
                Uri uri = FileProvider.getUriForFile(this, getPackageName() + ".fileprovider", f);
                Intent s = new Intent(Intent.ACTION_SEND);
                s.setType(mimeOf(f.getName()));
                s.putExtra(Intent.EXTRA_STREAM, uri);
                s.setClipData(ClipData.newRawUri(f.getName(), uri));
                s.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                startActivity(Intent.createChooser(s, f.getName()));
            } catch (Exception e) {
                Log.w(TAG, "Teilen fehlgeschlagen", e);
            }
        });
    }

    /** Is the file somewhere in the app's private data folder (files, cache, shared_prefs, databases …)? */
    private boolean underDataDir(File f) throws Exception {
        File root = getDataDir();
        if (root != null && f.getPath().startsWith(root.getCanonicalPath() + File.separator)) return true;
        return underAppDirs(f);
    }

    private boolean underAppDirs(File f) throws Exception {
        File[] roots = {getFilesDir(), getExternalFilesDir(null), getCacheDir()};
        for (File r : roots) {
            if (r != null && f.getPath().startsWith(r.getCanonicalPath() + File.separator)) return true;
        }
        return false;
    }

    private static String mimeOf(String name) {
        String n = name.toLowerCase(Locale.ROOT);
        if (n.endsWith(".wav")) return "audio/wav";
        if (n.endsWith(".mid") || n.endsWith(".midi")) return "audio/midi";
        if (n.endsWith(".ptbl") || n.endsWith(".ptable")) return "application/x-patchtable";
        if (n.endsWith(".json")) return "application/json";
        return "application/octet-stream";
    }
}
