-- Why the last translation attempt failed; NULL while pending or after success.
ALTER TABLE phrases ADD COLUMN translation_error TEXT;
