-- The agent that opened it. NULL for the human, and for every tab from before there were agents.
ALTER TABLE tab ADD COLUMN opened_by INTEGER;
