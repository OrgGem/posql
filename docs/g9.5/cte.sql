-- T1
WITH [Latest] AS (
    SELECT [s].[OrderId], MAX([s].[DeliveredDay]) AS [LastDay]
    FROM [dbo].[Shipments] AS [s]
    GROUP BY [s].[OrderId]
)
SELECT [l].[OrderId], [l].[LastDay]
FROM [Latest] AS [l]
WHERE [l].[OrderId] <= @n
ORDER BY [l].[OrderId]

-- T2
WITH [Delivered] AS (
    SELECT [s].[OrderId], [s].[DeliveredDay]
    FROM [dbo].[Shipments] AS [s]
    WHERE [s].[DeliveredDay] IS NOT NULL
), [Totals] AS (
    SELECT [d].[OrderId], COUNT(*) AS [DeliveredCount]
    FROM [Delivered] AS [d]
    GROUP BY [d].[OrderId]
)
SELECT [t].[OrderId], [t].[DeliveredCount]
FROM [Totals] AS [t]
WHERE [t].[OrderId] <= @n
ORDER BY [t].[OrderId]
