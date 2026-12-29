// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Signs an APK with a key pair (PKCS#8 PEM key, X.509 PEM certificate) through
// Google's apksig library: APK signature schemes v2 and v3, entries aligned.
//
//   java -cp apksig.jar;classes ApkSign <key.pem> <cert.pem> <in.apk> <out.apk> <min-sdk>

import com.android.apksig.ApkSigner;

import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.KeyFactory;
import java.security.PrivateKey;
import java.security.cert.CertificateFactory;
import java.security.cert.X509Certificate;
import java.security.spec.PKCS8EncodedKeySpec;
import java.util.Base64;
import java.util.List;

public final class ApkSign {
    private static final String KEY_BEGIN = "-----BEGIN PRIVATE KEY-----";   // public-tree: allow (a marker)
    private static final String KEY_END = "-----END PRIVATE KEY-----";

    public static void main(String[] args) throws Exception {
        if (args.length != 5) {
            throw new IllegalArgumentException("usage: ApkSign <key.pem> <cert.pem> <in.apk> <out.apk> <min-sdk>");
        }
        PrivateKey key = privateKey(new File(args[0]));
        X509Certificate certificate;
        try (InputStream input = new FileInputStream(args[1])) {
            certificate = (X509Certificate) CertificateFactory.getInstance("X.509").generateCertificate(input);
        }
        ApkSigner.SignerConfig signer =
                new ApkSigner.SignerConfig.Builder("LUZARIX", key, List.of(certificate)).build();
        new ApkSigner.Builder(List.of(signer))
                .setInputApk(new File(args[2]))
                .setOutputApk(new File(args[3]))
                .setMinSdkVersion(Integer.parseInt(args[4]))
                .setV1SigningEnabled(false)
                .setV2SigningEnabled(true)
                .setV3SigningEnabled(true)
                .build()
                .sign();
    }

    /** A PKCS#8 PEM private key (`BEGIN PRIVATE KEY`), RSA. */
    private static PrivateKey privateKey(File file) throws Exception {
        String pem = Files.readString(file.toPath(), StandardCharsets.US_ASCII);
        int begin = pem.indexOf(KEY_BEGIN);
        int end = pem.indexOf(KEY_END);
        if (begin < 0 || end < begin) {
            throw new IllegalArgumentException(file + " is not a PKCS#8 PEM private key");
        }
        String body = pem.substring(begin + KEY_BEGIN.length(), end).replaceAll("\\s", "");
        return KeyFactory.getInstance("RSA").generatePrivate(new PKCS8EncodedKeySpec(Base64.getDecoder().decode(body)));
    }
}
