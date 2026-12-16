-- Languages used to capture in each session ("From" / "To" on the capture screen).
-- NULL in older sessions: the app then uses the languages of the most recent session that has them.
ALTER TABLE sessions ADD COLUMN source_lang TEXT;
ALTER TABLE sessions ADD COLUMN target_lang TEXT;
