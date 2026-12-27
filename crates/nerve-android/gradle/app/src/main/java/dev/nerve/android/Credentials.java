package dev.nerve.android;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import java.util.Arrays;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** Device credentials, encrypted with a key that stays in the Android keystore. */
final class Credentials {
    private static final String KEY = "nerve-credentials";
    private static final String CIPHER = "AES/GCM/NoPadding";
    private static final int IV_BYTES = 12;

    private Credentials() {}

    /** The credential of a server, or null when there is none. */
    static synchronized String load(Context context, String origin) throws Exception {
        String stored = preferences(context).getString(origin, null);
        if (stored == null) return null;
        byte[] bytes = Base64.decode(stored, Base64.NO_WRAP);
        Cipher cipher = Cipher.getInstance(CIPHER);
        cipher.init(Cipher.DECRYPT_MODE, key(), new GCMParameterSpec(128, bytes, 0, IV_BYTES));
        cipher.updateAAD(origin.getBytes(StandardCharsets.UTF_8));
        byte[] plain = cipher.doFinal(Arrays.copyOfRange(bytes, IV_BYTES, bytes.length));
        return new String(plain, StandardCharsets.UTF_8);
    }

    /** Keeps the credential of a server; an empty one removes it. */
    static synchronized void store(Context context, String origin, String credential)
            throws Exception {
        SharedPreferences.Editor editor = preferences(context).edit();
        if (credential.isEmpty()) {
            editor.remove(origin).commit();
            return;
        }
        Cipher cipher = Cipher.getInstance(CIPHER);
        cipher.init(Cipher.ENCRYPT_MODE, key());
        cipher.updateAAD(origin.getBytes(StandardCharsets.UTF_8));
        byte[] sealed = cipher.doFinal(credential.getBytes(StandardCharsets.UTF_8));
        byte[] iv = cipher.getIV();
        byte[] bytes = Arrays.copyOf(iv, iv.length + sealed.length);
        System.arraycopy(sealed, 0, bytes, iv.length, sealed.length);
        editor.putString(origin, Base64.encodeToString(bytes, Base64.NO_WRAP)).commit();
    }

    private static SharedPreferences preferences(Context context) {
        return context.getSharedPreferences("credentials", Context.MODE_PRIVATE);
    }

    private static SecretKey key() throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        SecretKey key = (SecretKey) store.getKey(KEY, null);
        return key != null ? key : createKey();
    }

    private static SecretKey createKey() throws GeneralSecurityException {
        KeyGenerator generator =
                KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        int purposes = KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT;
        generator.init(new KeyGenParameterSpec.Builder(KEY, purposes)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build());
        return generator.generateKey();
    }
}
