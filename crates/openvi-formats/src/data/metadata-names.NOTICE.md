# Metadata display names

The metadata-name table is from [asm512/gta6-name-recovery](https://github.com/asm512/gta6-name-recovery),
commit `0efa5cd264ffc73e8ba1391f7b794fe518b977b7`, `data/names.tsv`.
Copyright (c) 2026 asm512; MIT license (see metadata-names.LICENSE).

This data contains proposed field, struct and enum labels, not original game resources.
The original `kind` and `method` columns are retained. OpenVI checks each spelling against its
stored identifier and resolves fields and structs in separate namespaces. Conflicting names
are left unresolved. Hash equality alone does not prove a name is correct.

Names marked `cracked` or `judged` by the upstream table are shown with `~` and can be disabled
in the metadata viewer. `name list` and `game text` methods refer to existing text matches;
they are still community labels. OpenVI does not run the source project's recovery/search tools.
Source JSON and native resource bytes are unaffected by these display labels.
