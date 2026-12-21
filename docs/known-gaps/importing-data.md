# Importing data: known gaps

Some of these settings could live in the import window, in a user profile with default import settings, or in both. That is not decided yet.

## Only comma-separated files are supported

**Today:** CSV files are always read with a comma as the separator. A file that uses semicolons, tabs or anything else is not split into the right columns, or fails to open.

**Wanted:** Accept other separators, and let the user choose one if needed.

## Types are inferred from the first 100 rows only

**Today:** Column types, and the day and month order of dates, are detected from the first 100 rows. If later rows look different, the detected type can be wrong.

**Wanted:** Infer from a larger, random sample taken across the whole file, similar to what DuckDB does.

## Custom null markers are not recognised

**Today:** Only an empty cell is null. A single `N/A` or `-` in a column of numbers or dates makes the whole column text, so the user has to choose the type by hand.

**Wanted:** Let the user say how nulls are written in their file, so those cells are read as null and the column's type is detected without further help.
