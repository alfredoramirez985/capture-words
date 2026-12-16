-- When the session was finished; NULL while it is in progress. Capturing again reopens it.
ALTER TABLE sessions ADD COLUMN finished_at DATETIME;

-- Manual reading order set on the review screen; NULL means capture order.
ALTER TABLE phrases ADD COLUMN position INTEGER;

-- AI-generated study guide for a session (JSON), one per session, replaced on regenerate.
CREATE TABLE study_guides (
    session_id INTEGER PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    content TEXT NOT NULL,
    provider TEXT NOT NULL,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
