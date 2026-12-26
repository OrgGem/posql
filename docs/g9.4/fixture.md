# G9.4 · Dữ liệu chuẩn và phép đối chiếu PostgreSQL

[Giới hạn review](../g9.4.md#giới-hạn-kế-hoạch-và-review) · [Các hàng chuẩn](cases.json) · [LINQ ngoại tuyến](linq.md) · [Nghiệm thu](acceptance.md). Các lệnh SQL dưới đây là phép tham chiếu độc lập do nhóm lab viết cho PG. Đã đối chiếu qua [gateway Rust](results.md). Dữ liệu đo tải được tạo riêng.

## Bảng và quan hệ đề xuất

Kế thừa [format 3](../../crates/posql-catalog/src/lab-v3.toml), tăng `format` thành 4, giữ các ID, vai trò, chính sách và CHECK hiện có. Đặt tên vật lý trong `public`. Các cột mới mang ID theo đúng thứ tự trong bảng dưới. Các cột có dấu hỏi cho phép NULL. `LineTotal` là tiền của dòng đã được lưu, không suy ra từ giá hiện tại của Products.

| ID bảng | Bảng TDS → PG | ID cột và ánh xạ | Khóa chính theo thứ tự |
|---|---|---|---|
| 10 | Customers → customers | 101 Id, 102 Name?, 103 RegionId? | 101 |
| 20 | Regions → regions | 201 Id, 202 Code, 203 Active | 201 |
| 30 | Products → products | 301–313 giữ nguyên 13 cột của G9.3 | 301 |
| 40 | Orders → orders | 401 Id → order_id, 402 CustomerId → customer_id, 403 PreviousOrderId? → previous_order_id | 401 |
| 50 | OrderLines → order_lines | 501 OrderId → order_id, 502 LineNo → line_no, 503 ProductId → product_id, 504 Quantity → quantity, 505 LineTotal → line_total | 501, 502 |
| 60 | Payments → payments | 601 Id → payment_id, 602 OrderId? → order_id, 603 Amount? → amount | 601 |

Mỗi bảng trong file được cấp `permissions = ["select"]`. Cột mới dùng `pg = "int4"` và `tds = "int"`, trừ 505 và 603 dùng `numeric(12,2)` và `decimal(12,2)`. Khai báo sáu cạnh theo chiều FK tới PK. Ví dụ tự nối dùng `from = [40,403]` và `to = [40,401]` trong một `[[joins]]` riêng.

| Từ | Đến | Dùng trong |
|---|---|---|
| 10.103 | 20.201 | R06, R17 |
| 40.402 | 10.101 | R15, R16 theo chiều ngược, R17 |
| 40.403 | 40.401 | R18, hai bí danh trên một bảng |
| 50.501 | 40.401 | R15, R17 |
| 50.503 | 30.301 | R15, R17 |
| 60.602 | 40.401 | R17 và kiểm RIGHT/FULL |

## Cách dựng và kiểm độc lập

Chỉ dùng PG tạm ở lab, tài khoản quản trị riêng cho DDL. Theo [hạ tầng PostgreSQL](../../tests/smoke.py), [declare_schema](../../tests/clients/orm/g91.py), [extend_fixture](../../tests/clients/orm/g92.py) và [products](../../tests/clients/orm/fixture93.py), dựng ba bảng cũ với 9 khách, 2 vùng và 6 sản phẩm. Giữ `sort_key` ngoài catalog. Tạo ba bảng mới dưới đây rồi nạp `fixture.Orders.rows`, `fixture.OrderLines.rows` và `fixture.Payments.rows` trong [JSON](cases.json) theo thứ tự. Nạp đúng 6 đơn, 7 dòng và 8 khoản thanh toán. Dùng thứ tự trường `columns`, chuyển giá từ chuỗi thập phân, giữ NULL. DDL không đi qua TDS.

```sql
CREATE TABLE public.orders (
  order_id int4 PRIMARY KEY, customer_id int4 NOT NULL REFERENCES public.customers,
  previous_order_id int4 REFERENCES public.orders
);
CREATE TABLE public.order_lines (
  order_id int4 REFERENCES public.orders, line_no int4,
  product_id int4 NOT NULL REFERENCES public.products, quantity int4 NOT NULL,
  line_total numeric(12,2) NOT NULL CHECK (line_total > '-Infinity'::numeric AND line_total < 'Infinity'::numeric),
  PRIMARY KEY (order_id, line_no)
);
CREATE TABLE public.payments (
  payment_id int4 PRIMARY KEY, order_id int4 REFERENCES public.orders,
  amount numeric(12,2) CHECK (amount > '-Infinity'::numeric AND amount < 'Infinity'::numeric)
);
GRANT SELECT ON public.orders, public.order_lines, public.payments TO posql_reader;
```

Trong phiên chỉ đọc với role `posql_reader`, đặt `search_path=pg_catalog,public`. Dùng PREPARE với một tham số int và EXECUTE theo `args` của từng ca. Đọc theo vị trí cột. Chuẩn hóa SKU thành chuỗi số và tiền thành chuỗi giữ hai chữ số sau dấu phẩy, riêng Mean giữ sáu. So đúng thứ tự cho R15–R21. Với R22–R26, so số lần xuất hiện của từng hàng, kể cả NULL. Thứ tự NULL trước rồi số tăng trong JSON chỉ để trình bày.

**Lưu ý về fixture cũ.** R01–R03 cần 3 khách. Trên đường chạy cả 324 ca, chuẩn bị một database có 3 khách và các bảng mới rỗng, database kia có đầy đủ sáu bảng và dữ liệu trên. Cả hai dùng cùng binary và TOML. Không nạp đơn của khách 4 trước khách 4.

## Mười hai phép đọc đối chứng

PG dùng tên vật lý và cú pháp riêng. `USING` ở đây chỉ phục vụ đối chứng. Các lệnh do EF phát dùng ON. Biểu thức AVG của PG là phép so độc lập cho các giá trị đã chọn. Kiểm làm tròn tại cận theo [ADR 0010](../decisions/0010-g94.md#kiểu-tổng-hợp) trước khi dùng cho miền dữ liệu rộng hơn.

```sql
PREPARE r15(int) AS
SELECT o.order_id, l.line_no, c.customer_id, p.product_id, p.sku, l.line_total
FROM orders o JOIN customers c USING (customer_id)
JOIN order_lines l USING (order_id) JOIN products p USING (product_id)
WHERE o.order_id <= $1 ORDER BY o.order_id, l.line_no;

PREPARE r16(int) AS
SELECT c.customer_id, o.order_id FROM customers c LEFT JOIN orders o USING (customer_id)
WHERE c.customer_id <= $1 ORDER BY c.customer_id, o.order_id NULLS FIRST;

PREPARE r17(int) AS
SELECT o.order_id, l.line_no, p.product_id, r.region_id, a.payment_id, a.amount
FROM orders o JOIN customers c USING (customer_id) JOIN order_lines l USING (order_id)
JOIN products p USING (product_id) LEFT JOIN regions r USING (region_id)
LEFT JOIN payments a ON a.order_id=o.order_id
WHERE o.order_id <= $1 ORDER BY o.order_id, l.line_no, a.payment_id NULLS FIRST;

PREPARE r18(int) AS
SELECT o.order_id, prev.order_id AS prior_id FROM orders o
LEFT JOIN orders prev ON o.previous_order_id=prev.order_id WHERE o.order_id <= $1 ORDER BY o.order_id;

PREPARE r19(int) AS
SELECT order_id, COALESCE(SUM(quantity)::int,0) AS units,
COALESCE(SUM(line_total),0.0)::numeric(38,2) AS total, MIN(quantity), MAX(quantity)
FROM order_lines WHERE order_id <= $1 GROUP BY order_id ORDER BY order_id;

PREPARE r20(int) AS
SELECT customer_id, COUNT(*)::int FROM orders GROUP BY customer_id HAVING COUNT(*)::int >= $1 ORDER BY customer_id;

PREPARE r21(int) AS
SELECT order_id,AVG(amount)::numeric(38,6) FROM payments WHERE payment_id <= $1 GROUP BY order_id ORDER BY order_id NULLS FIRST;

PREPARE r22(int) AS
SELECT DISTINCT region_id FROM customers WHERE customer_id <= $1;

PREPARE r23(int) AS
SELECT previous_order_id FROM orders WHERE order_id <= $1 UNION SELECT order_id FROM payments WHERE payment_id <= $1;

PREPARE r24(int) AS
SELECT previous_order_id FROM orders WHERE order_id <= $1 UNION ALL SELECT order_id FROM payments WHERE payment_id <= $1;

PREPARE r25(int) AS
SELECT previous_order_id FROM orders WHERE order_id <= $1 EXCEPT SELECT order_id FROM payments WHERE payment_id <= $1;

PREPARE r26(int) AS
SELECT previous_order_id FROM orders WHERE order_id <= $1 INTERSECT SELECT order_id FROM payments WHERE payment_id <= $1;

EXECUTE r17(106);
EXECUTE r21(108);
```

## Kết quả khảo sát ngày 26-12-2026

- SHA-256 `cases.json` là `3fe061421febc4c3bdfc57ac959110c1ed9459e9bb313ff482faef2f5e94cbcd`. Mỗi tham chiếu `existing` lưu riêng hash và số ca trực tiếp của tệp cũ. Giữ nguyên cả ba tệp cũ.
- Đối chiếu 48 kết quả bằng SQL riêng trên PostgreSQL 17.12 trong container tạm. Đúng 137 hàng và 13 tập rỗng, gồm R15–R18 có 63 hàng và 4 tập rỗng, R19–R22 có 35 và 4, R23–R26 có 39 và 5. Đây là một lượt kiểm dữ liệu chuẩn, không nhân ba hoặc cộng vào số ca đã chạy qua gateway.
- Orders FULL JOIN Payments theo `o.order_id=p.order_id` cho 11 hàng, COUNT của khóa Orders bằng 9 và COUNT khóa Payments bằng 8. Với LEFT JOIN, thêm `p.payment_id <= 102` vào ON cho 7 hàng. Chuyển điều kiện đó xuống WHERE còn 2.
- Công thức hệ số của AVG với `(A,N)` lần lượt `(10010000,3)`, `(-10010000,3)`, `(10000,20000)` và `(-10000,20000)` trả `3.336667`, `-3.336667`, `0.000001` và `-0.000001`. Chưa đo kết quả tương ứng trên SQL Server. Không dùng số thực JavaScript làm chuẩn cho 38 chữ số.
