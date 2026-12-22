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
Extend cooperative cancellation to MTP shell copies and package restore.
8. Ensure worker panics cannot leave the queue permanently busy.
9. Add recovery guidance for locked files and permission failures.
10. Give archive/package temporary outputs unique names; per-run phone staging directories remain future work.
11. Clean abandoned staging files only when their ownership is provable.

## Queue, copy engine, and throughput
12. Add per-file byte progress.
13. Add a stop-after-current-file option.
14. Support retry with configurable backoff for transient removable-drive errors.
15. Adapt worker count based on destination type and observed performance.
16. Prioritize small files optionally to improve perceived responsiveness.
17. Add queue sorting and drag-to-reorder.
18. Add duplicate-file grouping and skip/rename rules.
19. Add a safe destination-change confirmation when pending items exist.
20. Add bounded queue sizes and a streaming directory scan for huge trees.
21. Add natural sorting for the visible queue.
22. Add include/exclude glob patterns.
23. Add an optional copy-only-newer policy.
24. Add an optional compare-by-hash policy.
25. Add configurable buffer size with a safe default.
26. Display current transfer rate without smoothing away stalls.

## User experience and accessibility
27. Group queue entries by source folder.
28. Add an activity log with copyable diagnostics.
29. Add a confirmation before canceling active transfers.
30. Add an undoable remove-from-queue action.
31. Expand keyboard shortcuts and add tooltips for all actions.
32. Add an accessible high-contrast theme.
33. Add an automatic system-theme option and high contrast support.
34. Add localization infrastructure and Arabic translation.
35. Improve RTL layout and bidirectional path rendering.
36. Make the window layout responsive to smaller screens.
37. Add configurable font size.
38. Add screen-reader labels for progress and controls.
39. Add notifications when a transfer finishes or fails.
40. Add a tray mode with explicit opt-in.
41. Add a first-run guide and safe destination explanation.
42. Add a compact mode for low-resolution displays.
43. Add clearer status colors and non-color state labels.
44. Add expandable error details with a copy button.
45. Add elapsed time to the completion summary.

## Destination and device handling
46. Detect removable-drive insertion and removal while the app is open.
47. Add drive labels, capacity, free space, and filesystem to target selection.
48. Detect exFAT/FAT32 limitations such as maximum file size.
49. Detect mapped-network availability and reconnect status.
50. Add network target latency hints.
51. Make MTP device selection resilient to duplicate device names.
52. Handle MTP disconnection during enumeration and writes.
53. Add phone target capacity estimate where the protocol permits it.
54. Support configurable MTP existing-file policy.
55. Verify MTP copies after the shell reports completion.
56. Add a user-controlled MTP timeout.
57. Prefer a stable Windows MTP API over shell automation if one becomes practical.

## Compression and game packages
58. Add compression levels with a speed/size explanation.
59. Add a manifest schema version and backward-compatibility tests.
60. Include file sizes in the archive manifest.
61. Include hashes in the archive manifest optionally.
62. Verify archive contents against the manifest before restoring.
63. Add a safe archive preview before extraction.
64. Apply strict decompressed-size limits when restoring untrusted archives.
65. Preserve timestamps and selected file attributes where appropriate.
66. Add a package dry-run report with detected install and save folders.
67. Let users choose which save folders are included.
68. Warn if save data is large or likely cloud-synchronized.
69. Add a preview of config files that will have paths rewritten.
70. Make path replacement encoding-aware and preserve file encoding.
71. Skip binary files and avoid altering unrelated occurrences in config files.
72. Add a restore conflict dialog for existing install folders.
73. Add a package integrity digest and format documentation.
74. Test malicious archive entries and path traversal cases.
75. Add cancellation and progress reporting during restore.

## Settings, diagnostics, and maintainability
76. Store portable settings beside the executable only when writable; otherwise use a user data folder.
77. Add structured logs with rotating size limits.
78. Redact usernames and sensitive paths in exported reports.
79. Add a diagnostics export button.
80. Add app version and build commit to diagnostics.
81. Add a self-check for required Windows components.
82. Add an update-check option that is off by default.
83. Add graceful shutdown behavior for active writes.
84. Add panic reporting to a log file in debug builds.
85. Add unit tests for path planning, queue state, and conflict policies.
86. Add property-based tests for path sanitization.
87. Add fuzz tests for package manifests and archive entries.
88. Add CI formatting and clippy checks.
89. Add dependency auditing and automated update checks.
90. Add Windows 10 compatibility tests for the release artifact.
91. Test on both x64 and ARM64 Windows.
92. Add a reproducible-build checklist and build provenance.
93. Add release artifact signing.
94. Add checksum verification instructions to the UI.

## Product capabilities
95. Add a compare-source-and-destination preview before transfer.
96. Add folder synchronization with explicit one-way semantics.
97. Add an optional verified backup mode that never deletes source files.
98. Add file-type profiles for media, games, and documents.
99. Add an opt-in encrypted archive format with a documented recovery model.
