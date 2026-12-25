-- 0043: a download's own seeding rule (Appendix F, I49): NULL follows the default in Settings, Downloads;
-- otherwise 'stop', 'keep', 'ratio:<tenths>' or 'hours:<hours>' (crates/downloads/src/backend.rs seeding_rule).
ALTER TABLE downloads ADD COLUMN seeding TEXT;
