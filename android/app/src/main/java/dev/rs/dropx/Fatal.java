package dev.rs.dropx;

import java.io.IOException;

/** A failure that retrying cannot fix; the message is shown to the user. */
final class Fatal extends IOException {
    Fatal(String message) {
        super(message);
    }
}
