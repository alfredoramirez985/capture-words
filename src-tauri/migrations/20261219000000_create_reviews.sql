-- Spaced repetition state of each phrase (SM-2). A phrase with no row has never been reviewed:
-- it is new, and due as soon as it has a translation. Editing the phrase deletes its row.
CREATE TABLE reviews (
    phrase_id INTEGER PRIMARY KEY REFERENCES phrases(id) ON DELETE CASCADE,
    -- Local date (YYYY-MM-DD) from which it is due again.
    due_on TEXT NOT NULL,
    interval_days INTEGER NOT NULL,
    ease REAL NOT NULL,
    repetitions INTEGER NOT NULL,
    lapses INTEGER NOT NULL DEFAULT 0,
    last_reviewed_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX reviews_due_on ON reviews (due_on);
