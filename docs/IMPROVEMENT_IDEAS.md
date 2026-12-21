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
8. Make cancellation cooperative during compression and package creation.
9. Ensure worker panics cannot leave the queue permanently busy.
10. Add recovery guidance for locked files and permission failures.
11. Support safe retry of only failed queue entries.
12. Add a distinct canceled state instead of presenting cancellation as a skip.
13. Make progress accounting correct after retries and source additions.
14. Give archive/package temporary outputs unique names; per-run phone staging directories remain future work.
15. Clean abandoned staging files only when their ownership is provable.

## Queue, copy engine, and throughput
16. Display done, skipped, queued, active, and failed counts; canceled remains a future distinct state.
17. Add per-file byte progress.
18. Add queue-level pause, resume, and cancel controls with clear semantics.
19. Add a stop-after-current-file option.
20. Support retry with configurable backoff for transient removable-drive errors.
21. Adapt worker count based on destination type and observed performance.
22. Prioritize small files optionally to improve perceived responsiveness.
23. Add queue sorting and drag-to-reorder.
24. Support clearing completed items without clearing the queue.
25. Add duplicate-file grouping and skip/rename rules.
26. Add a safe destination-change confirmation when pending items exist.
27. Add bounded queue sizes and a streaming directory scan for huge trees.
28. Add natural sorting for the visible queue.
29. Add include/exclude glob patterns.
30. Add an optional copy-only-newer policy.
31. Add an optional compare-by-hash policy.
32. Add configurable buffer size with a safe default.
33. Display current transfer rate without smoothing away stalls.

## User experience and accessibility
34. Group queue entries by source folder.
35. Add an activity log with copyable diagnostics.
36. Add a confirmation before canceling active transfers.
37. Add an undoable remove-from-queue action.
38. Expand keyboard shortcuts and add tooltips for all actions.
39. Add an accessible high-contrast theme.
40. Add an automatic system-theme option and high contrast support.
41. Add localization infrastructure and Arabic translation.
42. Improve RTL layout and bidirectional path rendering.
43. Make the window layout responsive to smaller screens.
44. Add configurable font size.
45. Add screen-reader labels for progress and controls.
46. Add notifications when a transfer finishes or fails.
47. Add a tray mode with explicit opt-in.
48. Add a first-run guide and safe destination explanation.
49. Add a compact mode for low-resolution displays.
50. Add clearer status colors and non-color state labels.
51. Add expandable error details with a copy button.
52. Add elapsed time to the completion summary.

## Destination and device handling
53. Detect removable-drive insertion and removal while the app is open.
54. Add drive labels, capacity, free space, and filesystem to target selection.
55. Detect exFAT/FAT32 limitations such as maximum file size.
56. Detect mapped-network availability and reconnect status.
57. Add network target latency hints.
58. Make MTP device selection resilient to duplicate device names.
59. Handle MTP disconnection during enumeration and writes.
60. Add phone target capacity estimate where the protocol permits it.
61. Support configurable MTP existing-file policy.
62. Verify MTP copies after the shell reports completion.
63. Add a user-controlled MTP timeout.
64. Prefer a stable Windows MTP API over shell automation if one becomes practical.

## Compression and game packages
65. Add compression levels with a speed/size explanation.
66. Add a manifest schema version and backward-compatibility tests.
67. Include file sizes in the archive manifest.
68. Include hashes in the archive manifest optionally.
69. Verify archive contents against the manifest before restoring.
70. Add a safe archive preview before extraction.
71. Apply strict decompressed-size limits when restoring untrusted archives.
72. Reject duplicate and ambiguous archive paths.
73. Reject package entries not declared by the package manifest.
74. Validate all package metadata before writing any restore data.
75. Restore into a staging directory and commit only after validation.
76. Preserve timestamps and selected file attributes where appropriate.
77. Add a package dry-run report with detected install and save folders.
78. Let users choose which save folders are included.
79. Warn if save data is large or likely cloud-synchronized.
80. Add a preview of config files that will have paths rewritten.
81. Make path replacement encoding-aware and preserve file encoding.
82. Skip binary files and avoid altering unrelated occurrences in config files.
83. Add a restore conflict dialog for existing install folders.
84. Add a package integrity digest and format documentation.
85. Test malicious archive entries and path traversal cases.
86. Add cancellation and progress reporting during restore.

## Settings, diagnostics, and maintainability
87. Store portable settings beside the executable only when writable; otherwise use a user data folder.
88. Add structured logs with rotating size limits.
89. Redact usernames and sensitive paths in exported reports.
90. Add a diagnostics export button.
91. Add app version and build commit to diagnostics.
92. Add a self-check for required Windows components.
93. Add an update-check option that is off by default.
94. Add graceful shutdown behavior for active writes.
95. Add panic reporting to a log file in debug builds.
96. Add unit tests for path planning, queue state, and conflict policies.
97. Add property-based tests for path sanitization.
98. Add fuzz tests for package manifests and archive entries.
99. Add CI formatting and clippy checks.
100. Add dependency auditing and automated update checks.
101. Add Windows 10 compatibility tests for the release artifact.
102. Test on both x64 and ARM64 Windows.
103. Add a reproducible-build checklist and build provenance.
104. Add release artifact signing.
105. Add checksum verification instructions to the UI.

## Product capabilities
106. Add a compare-source-and-destination preview before transfer.
107. Add folder synchronization with explicit one-way semantics.
108. Add an optional verified backup mode that never deletes source files.
109. Add file-type profiles for media, games, and documents.
110. Add an opt-in encrypted archive format with a documented recovery model.
