# SwiftCarry: Remaining improvement ideas

This file now contains only ideas that remain unimplemented or partially implemented. Features completed in this pass have been removed from the backlog.

## Reliability and data safety
1. Validate archive and manifest as a matched pair before replacing existing files.
2. Use unique partial paths for every copy worker to avoid collisions.
3. Verify copied files with size and optional hash checks.
4. Detect source changes during a transfer and report them.
5. Preserve old destinations if any replacement step fails.
6. Make source-to-destination overlap detection cover directories and symlinks.
7. Prevent accidental self-copy and recursive destination inclusion.
8. Extend cooperative cancellation to MTP shell copies and package restore.
9. Ensure worker panics cannot leave the queue permanently busy.
10. Add recovery guidance for locked files and permission failures.
11. Give archive/package temporary outputs unique names; per-run phone staging directories remain future work.
12. Clean abandoned staging files only when their ownership is provable.

## Queue, copy engine, and throughput
13. Add per-file byte progress.
14. Add a stop-after-current-file option.
15. Support retry with configurable backoff for transient removable-drive errors.
16. Adapt worker count based on destination type and observed performance.
17. Prioritize small files optionally to improve perceived responsiveness.
18. Add queue sorting and drag-to-reorder.
19. Add duplicate-file grouping and skip/rename rules.
20. Add bounded queue sizes and a streaming directory scan for huge trees.
21. Add include/exclude glob patterns.
22. Add an optional copy-only-newer policy.
23. Add an optional compare-by-hash policy.
24. Add configurable buffer size with a safe default.
25. Display current transfer rate without smoothing away stalls.

## User experience and accessibility
26. Add an activity log with copyable diagnostics.
27. Add an undoable remove-from-queue action.
28. Expand keyboard shortcuts and add tooltips for all actions.
29. Add an automatic system-theme option and high contrast support.
30. Add localization infrastructure and Arabic translation.
31. Improve RTL layout and bidirectional path rendering.
32. Make the window layout responsive to smaller screens.
33. Add screen-reader labels for progress and controls.
34. Add notifications when a transfer finishes or fails.
35. Add a tray mode with explicit opt-in.

## Destination and device handling
36. Detect removable-drive insertion and removal while the app is open.
37. Add drive labels, capacity, free space, and filesystem to target selection.
38. Detect exFAT/FAT32 limitations such as maximum file size.
39. Detect mapped-network availability and reconnect status.
40. Add network target latency hints.
41. Make MTP device selection resilient to duplicate device names.
42. Handle MTP disconnection during enumeration and writes.
43. Add phone target capacity estimate where the protocol permits it.
44. Support configurable MTP existing-file policy.
45. Verify MTP copies after the shell reports completion.
46. Add a user-controlled MTP timeout.
47. Prefer a stable Windows MTP API over shell automation if one becomes practical.

## Compression and game packages
48. Add compression levels with a speed/size explanation.
49. Add a manifest schema version and backward-compatibility tests.
50. Include file sizes in the archive manifest.
51. Include hashes in the archive manifest optionally.
52. Verify archive contents against the manifest before restoring.
53. Add a safe archive preview before extraction.
54. Apply strict decompressed-size limits when restoring untrusted archives.
55. Preserve timestamps and selected file attributes where appropriate.
56. Add a package dry-run report with detected install and save folders.
57. Let users choose which save folders are included.
58. Warn if save data is large or likely cloud-synchronized.
59. Add a preview of config files that will have paths rewritten.
60. Make path replacement encoding-aware and preserve file encoding.
61. Skip binary files and avoid altering unrelated occurrences in config files.
62. Add a restore conflict dialog for existing install folders.
63. Add a package integrity digest and format documentation.
64. Test malicious archive entries and path traversal cases.
65. Add cancellation and progress reporting during restore.

## Settings, diagnostics, and maintainability
66. Store portable settings beside the executable only when writable; otherwise use a user data folder.
67. Add structured logs with rotating size limits.
68. Redact usernames and sensitive paths in exported reports.
69. Add a diagnostics export button.
70. Add app version and build commit to diagnostics.
71. Add a self-check for required Windows components.
72. Add an update-check option that is off by default.
73. Add graceful shutdown behavior for active writes.
74. Add panic reporting to a log file in debug builds.
75. Add unit tests for path planning, queue state, and conflict policies.
76. Add property-based tests for path sanitization.
77. Add fuzz tests for package manifests and archive entries.
78. Add CI formatting and clippy checks.
79. Add dependency auditing and automated update checks.
80. Add Windows 10 compatibility tests for the release artifact.
81. Test on both x64 and ARM64 Windows.
82. Add a reproducible-build checklist and build provenance.
83. Add release artifact signing.
84. Add checksum verification instructions to the UI.

## Product capabilities
85. Add a compare-source-and-destination preview before transfer.
86. Add folder synchronization with explicit one-way semantics.
87. Add an optional verified backup mode that never deletes source files.
88. Add file-type profiles for media, games, and documents.
89. Add an opt-in encrypted archive format with a documented recovery model.
