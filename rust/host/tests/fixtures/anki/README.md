# Synthetic Anki compatibility fixtures

These fixtures were generated with the official Anki 26.11 collection, scheduling and sync APIs using only invented notes. The base and phone snapshots come from the same disposable server before and after a simulated phone review and note edit. They also contain generic, inferred, reverse and leech-policy examples. The SQL dumps preserve the Anki schema and protobuf metadata without committing an opaque review database. The scheduling JSON contains official FSRS and SM-2 new and same-day learning states for all four ratings.

The tests reconstruct disposable databases, run the firmware's native library and verify the resulting server snapshots. The official server executable can be supplied using `ANKI_SYNC_SERVER`.
