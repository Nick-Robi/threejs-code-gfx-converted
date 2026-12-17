## Summary

<!-- Briefly describe what this PR changes and why. -->

## Verification

- [ ] `python scripts/check_repository.py` passed
- [ ] `python scripts/done_contract.py validate` and `ci-check` passed
- [ ] `python tools/rehab/anti_slop_lint.py --repo .` passed
- [ ] `python -m unittest discover -s scripts -p "test_*.py" -v` passed
- [ ] `node scripts/comment_rules.ts --strict <changed-files>` and `node --test scripts/test_comment_rules.mjs` passed
- [ ] Rust workspace tests (`cargo test --workspace`) passed (if Rust code changed)
