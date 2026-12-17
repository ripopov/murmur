package dev.gpui.mobile;

import android.app.Activity;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.nio.ByteBuffer;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

public final class MurmurVault {
    private static final String ALIAS = "murmur.v1";
    private static SecretKey key() throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if (store.containsAlias(ALIAS)) return (SecretKey) store.getKey(ALIAS, null);
        KeyGenerator generator = KeyGenerator.getInstance("AES", "AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(ALIAS,
            KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256).build());
        return generator.generateKey();
    }

    // Only the explicit missing marker permits creation of new credentials.
    public static synchronized String access(Activity activity, String name, String operation, String value) {
        try {
            SharedPreferences prefs = activity.getSharedPreferences(ALIAS, 0);
            if ("delete".equals(operation)) return prefs.edit().remove(name).commit() ? "ok" : null;
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            byte[] aad = name.getBytes(StandardCharsets.UTF_8);
            if ("read".equals(operation)) {
                String stored = prefs.getString(name, null);
                if (stored == null) return "missing";
                byte[] data = Base64.decode(stored, Base64.NO_WRAP);
                cipher.init(Cipher.DECRYPT_MODE, key(), new GCMParameterSpec(128, data, 0, 12));
                cipher.updateAAD(aad);
                return "ok" + Base64.encodeToString(cipher.doFinal(data, 12, data.length - 12), Base64.NO_WRAP);
            }
            if (!"write".equals(operation)) return null;
            cipher.init(Cipher.ENCRYPT_MODE, key());
            cipher.updateAAD(aad);
            byte[] encrypted = cipher.doFinal(Base64.decode(value, Base64.NO_WRAP));
            if (cipher.getIV().length != 12) return null;
            byte[] data = ByteBuffer.allocate(12 + encrypted.length).put(cipher.getIV()).put(encrypted).array();
            return prefs.edit().putString(name, Base64.encodeToString(data, Base64.NO_WRAP)).commit() ? "ok" : null;
        } catch (Exception unavailable) {
            return null;
        }
    }
}
