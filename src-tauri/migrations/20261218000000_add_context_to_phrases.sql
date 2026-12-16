-- Optional short excerpt (a sentence or two) around the captured phrase, used to translate it
-- with the right meaning. Capped at 500 characters by the app: brief quotes for personal study.
ALTER TABLE phrases ADD COLUMN context TEXT;
