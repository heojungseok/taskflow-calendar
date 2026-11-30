package com.taskflow.identity.oauth;

import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.time.Clock;
import java.time.Duration;
import java.time.Instant;
import java.util.Base64;
import java.util.Optional;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.stereotype.Component;

@Component
public class OAuthStateSigner {

    private static final int NONCE_BYTES = 32;
    private static final String HMAC = "HmacSHA256";
    private static final Base64.Encoder ENCODER = Base64.getUrlEncoder().withoutPadding();

    public enum OAuthAttempt {
        NORMAL,
        CONSENT_RETRY
    }

    private final SecureRandom random = new SecureRandom();
    private final Clock clock;
    private final Duration ttl;
    private final byte[] key;

    @Autowired
    public OAuthStateSigner(@Value("${jwt.secret}") String secret) {
        this(Clock.systemUTC(), Duration.ofMinutes(10), secret);
    }

    OAuthStateSigner(Clock clock, Duration ttl, String secret) {
        this.clock = clock;
        this.ttl = ttl;
        this.key = hmac(secret.getBytes(StandardCharsets.UTF_8), "oauth-state");
    }

    public String generateState(OAuthAttempt attempt) {
        byte[] nonce = new byte[NONCE_BYTES];
        random.nextBytes(nonce);
        String payload = ENCODER.encodeToString(nonce) + "." + attempt.name() + "."
                + clock.instant().getEpochSecond();
        return payload + "." + ENCODER.encodeToString(hmac(key, payload));
    }

    public Optional<OAuthAttempt> verifyState(String state) {
        int signatureStart = state == null ? -1 : state.lastIndexOf('.');
        if (signatureStart < 0) {
            return Optional.empty();
        }
        String payload = state.substring(0, signatureStart);
        byte[] expected = ENCODER.encode(hmac(key, payload));
        byte[] actual = state.substring(signatureStart + 1).getBytes(StandardCharsets.US_ASCII);
        String[] parts = payload.split("\\.", -1);
        if (!MessageDigest.isEqual(expected, actual) || parts.length != 3 || expired(parts[2])) {
            return Optional.empty();
        }
        try {
            return Optional.of(OAuthAttempt.valueOf(parts[1]));
        } catch (IllegalArgumentException e) {
            return Optional.empty();
        }
    }

    private boolean expired(String issuedAtSeconds) {
        try {
            Instant issuedAt = Instant.ofEpochSecond(Long.parseLong(issuedAtSeconds));
            return !issuedAt.plus(ttl).isAfter(clock.instant());
        } catch (NumberFormatException e) {
            return true;
        }
    }

    private static byte[] hmac(byte[] key, String message) {
        try {
            Mac mac = Mac.getInstance(HMAC);
            mac.init(new SecretKeySpec(key, HMAC));
            return mac.doFinal(message.getBytes(StandardCharsets.UTF_8));
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException("HMAC unavailable", e);
        }
    }
}
