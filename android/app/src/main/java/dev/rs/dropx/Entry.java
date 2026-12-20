package dev.rs.dropx;

/** A file or folder in the Mac's shared folder. */
final class Entry {
    final String name;
    /** Server path, already URL-encoded; folders end with a slash. */
    final String path;
    final long size;
    /** Seconds since the epoch. */
    final long modified;
    final boolean folder;

    Entry(String name, String path, long size, long modified, boolean folder) {
        this.name = name;
        this.path = path;
        this.size = size;
        this.modified = modified;
        this.folder = folder;
    }
}
