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
20. Add a safe destination-change confirmation when pending items exist.
21. Add bounded queue sizes and a streaming directory scan for huge trees.
22. Add natural sorting for the visible queue.
23. Add include/exclude glob patterns.
24. Add an optional copy-only-newer policy.
25. Add an optional compare-by-hash policy.
26. Add configurable buffer size with a safe default.
27. Display current transfer rate without smoothing away stalls.

## User experience and accessibility
28. Group queue entries by source folder.
29. Add an activity log with copyable diagnostics.
30. Add a confirmation before canceling active transfers.
31. Add an undoable remove-from-queue action.
32. Expand keyboard shortcuts and add tooltips for all actions.
33. Add an accessible high-contrast theme.
34. Add an automatic system-theme option and high contrast support.
35. Add localization infrastructure and Arabic translation.
36. Improve RTL layout and bidirectional path rendering.
37. Make the window layout responsive to smaller screens.
38. Add configurable font size.
39. Add screen-reader labels for progress and controls.
40. Add notifications when a transfer finishes or fails.
41. Add a tray mode with explicit opt-in.
42. Add a first-run guide and safe destination explanation.
43. Add a compact mode for low-resolution displays.
44. Add clearer status colors and non-color state labels.
45. Add expandable error details with a copy button.
46. Add elapsed time to the completion summary.

## Destination and device handling
47. Detect removable-drive insertion and removal while the app is open.
48. Add drive labels, capacity, free space, and filesystem to target selection.
49. Detect exFAT/FAT32 limitations such as maximum file size.
50. Detect mapped-network availability and reconnect status.
51. Add network target latency hints.
52. Make MTP device selection resilient to duplicate device names.
53. Handle MTP disconnection during enumeration and writes.
54. Add phone target capacity estimate where the protocol permits it.
55. Support configurable MTP existing-file policy.
56. Verify MTP copies after the shell reports completion.
57. Add a user-controlled MTP timeout.
58. Prefer a stable Windows MTP API over shell automation if one becomes practical.

## Compression and game packages
59. Add compression levels with a speed/size explanation.
60. Add a manifest schema version and backward-compatibility tests.
61. Include file sizes in the archive manifest.
62. Include hashes in the archive manifest optionally.
63. Verify archive contents against the manifest before restoring.
64. Add a safe archive preview before extraction.
65. Apply strict decompressed-size limits when restoring untrusted archives.
66. Preserve timestamps and selected file attributes where appropriate.
67. Add a package dry-run report with detected install and save folders.
68. Let users choose which save folders are included.
69. Warn if save data is large or likely cloud-synchronized.
70. Add a preview of config files that will have paths rewritten.
71. Make path replacement encoding-aware and preserve file encoding.
72. Skip binary files and avoid altering unrelated occurrences in config files.
73. Add a restore conflict dialog for existing install folders.
74. Add a package integrity digest and format documentation.
75. Test malicious archive entries and path traversal cases.
76. Add cancellation and progress reporting during restore.

## Settings, diagnostics, and maintainability
77. Store portable settings beside the executable only when writable; otherwise use a user data folder.
78. Add structured logs with rotating size limits.
79. Redact usernames and sensitive paths in exported reports.
80. Add a diagnostics export button.
81. Add app version and build commit to diagnostics.
82. Add a self-check for required Windows components.
83. Add an update-check option that is off by default.
84. Add graceful shutdown behavior for active writes.
85. Add panic reporting to a log file in debug builds.
86. Add unit tests for path planning, queue state, and conflict policies.
87. Add property-based tests for path sanitization.
88. Add fuzz tests for package manifests and archive entries.
89. Add CI formatting and clippy checks.
90. Add dependency auditing and automated update checks.
91. Add Windows 10 compatibility tests for the release artifact.
92. Test on both x64 and ARM64 Windows.
93. Add a reproducible-build checklist and build provenance.
94. Add release artifact signing.
95. Add checksum verification instructions to the UI.

## Product capabilities
96. Add a compare-source-and-destination preview before transfer.
97. Add folder synchronization with explicit one-way semantics.
98. Add an optional verified backup mode that never deletes source files.
99. Add file-type profiles for media, games, and documents.
100. Add an opt-in encrypted archive format with a documented recovery model.
