SET NOCOUNT ON;
SET XACT_ABORT ON;
SELECT @@VERSION;
CREATE TABLE #probe (id int PRIMARY KEY, label nvarchar(50) NOT NULL, amount decimal(10,2) NULL);
BEGIN TRANSACTION;
INSERT INTO #probe VALUES (1, N'Hà Nội', 10.25), (2, N'Huế', NULL);
UPDATE #probe SET amount = amount + 1 WHERE id = 1;
IF NOT EXISTS (SELECT 1 FROM #probe WHERE id=1 AND label=N'Hà Nội' AND amount=11.25)
   OR NOT EXISTS (SELECT 1 FROM #probe WHERE id=2 AND amount IS NULL)
    THROW 51000, 'Write or read failed', 1;
DELETE FROM #probe WHERE id=2;
IF (SELECT COUNT(*) FROM #probe) <> 1 OR EXISTS (SELECT 1 FROM #probe WHERE id=2)
    THROW 51001, 'Delete failed', 1;
ROLLBACK TRANSACTION;
IF EXISTS (SELECT 1 FROM #probe)
    THROW 51002, 'Rollback failed', 1;
GO
