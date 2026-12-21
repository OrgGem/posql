SELECT version();
CREATE TEMP TABLE probe (id integer PRIMARY KEY, label text NOT NULL, amount numeric(10,2));
BEGIN;
INSERT INTO probe VALUES (1, 'Hà Nội', 10.25), (2, 'Huế', NULL);
UPDATE probe SET amount = amount + 1 WHERE id = 1;
DO $$
BEGIN
  IF NOT EXISTS (SELECT FROM probe WHERE id=1 AND label='Hà Nội' AND amount=11.25)
     OR NOT EXISTS (SELECT FROM probe WHERE id=2 AND amount IS NULL) THEN
    RAISE EXCEPTION 'Write or read failed';
  END IF;
END $$;
DELETE FROM probe WHERE id=2;
DO $$ BEGIN
  IF (SELECT count(*) FROM probe) <> 1 OR EXISTS (SELECT FROM probe WHERE id=2)
    THEN RAISE EXCEPTION 'Delete failed'; END IF;
END $$;
ROLLBACK;
DO $$ BEGIN
  IF EXISTS (SELECT FROM probe) THEN RAISE EXCEPTION 'Rollback failed'; END IF;
END $$;
