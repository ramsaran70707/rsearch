# Git Internals
Git stores content as objects addressed by the SHA-1 hash of their contents. Blobs hold file data, trees map names to blobs and other trees, and commits point to a tree and their parent commits. Branches are just files containing a commit hash, which is why creating a branch in Git is so cheap.
