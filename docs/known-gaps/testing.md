# Testing: known gaps

## The frontend has no test runner

**Today:** Only the Rust code has automated tests. The Angular app has no test runner, so its behaviour is checked by hand, and a change can break an existing screen without anyone noticing.

**Wanted:** Choose a test framework, which is not decided yet. Once it is, write tests for all frontend functionality that exists by then, not only for new features.
