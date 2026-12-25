# G8 · Thứ tự theo khóa chính

**[ORD-08 đã đạt](results.md) · [CHG-006](../coordination.md) cho [hợp đồng v0.7](../contracts.md).** [Luồng B](../streams/b-compiler.md) chỉ đổi SQL đích ở hai nơi trong compiler. Giữ tập T-SQL, giá trị trả về và quyền của [G7](../g7/results.md). [G8](../g8.md) vẫn còn PERF-08.

## Căn cứ và phạm vi

PostgreSQL mặc định xếp NULL cuối khi tăng dần và đầu khi giảm dần. Cách xếp này ngược với T-SQL. Riêng hai khóa chính đơn `customers.customer_id` và `orders.order_id` đều là `int4 NOT NULL`. Bỏ chỉ định vị trí NULL trên hai khóa này giữ nguyên thứ tự và cho phép planner tận dụng thứ tự của B-tree mặc định.

[Bản thử G7](../g7/review.md) giảm từ 4 xuống 0 nút Sort trên bốn trang của một triệu đơn. Ở bộ L, trang đầu 1.000 hàng lại tăng từ 29 lên 1.510 lượt trúng bộ đệm. [Bản thử](../evidence/g7/review-e0d6aa4/manifest.json) chưa được chấm tải. G8 kiểm riêng tính đúng của SQL, kế hoạch PG và độ trễ qua gateway theo [ma trận nghiệm thu](acceptance.md) và [lịch đo](benchmark.md).

## ORD-08 · SQL phải sinh

So riêng từng khóa sau khi phân giải tên và kiểm tra bí danh. Cột cuối là đoạn SQL chính xác trong `QueryPlan.sql`. Phần còn lại phải trùng từng byte với G7.

| T-SQL đã chấp nhận | G7 · `f31d5a7` | G8 · `b5d0933` |
|---|---|---|
| Customers · `Id` hoặc `Id ASC` | `customer_id ASC NULLS FIRST` | `customer_id ASC` |
| Customers · `Id DESC` | `customer_id DESC NULLS LAST` | `customer_id DESC` |
| Customers · `SortKey` hoặc `SortKey ASC` | `sort_key ASC NULLS FIRST` | `sort_key ASC NULLS FIRST` |
| Customers · `SortKey DESC` | `sort_key DESC NULLS LAST` | `sort_key DESC NULLS LAST` |
| Sales J1/J2 · `o.Id ASC` | `o.order_id ASC NULLS FIRST` | `o.order_id ASC` |

**Customers trong cả hai hồ sơ.** Trong [`order_and_limit`](../../crates/posql-compiler/src/lib.rs), chọn hậu tố theo `Field` và chiều của từng khóa. Giữ thứ tự các khóa, cả khi Id đứng sau SortKey hoặc không có trong SELECT. Không thay thế chuỗi trên toàn câu. Chẳng hạn `SELECT Id AS [NULLS FIRST] FROM dbo.Customers ORDER BY Id` phải giữ nguyên nhãn `"NULLS FIRST"`. Với [RPC trang sau](../g6/workload.md), gửi `@last=256` trước `@take=16` vẫn cho `params = [16, 256]`.

```sql
SELECT customer_id AS "Id", customer_name AS "Name" FROM ONLY public.customers WHERE customer_id > $2::integer ORDER BY customer_id ASC LIMIT $1::integer
```

Chiều giảm dùng `<` và `DESC` theo yêu cầu của client. Trang đầu bỏ WHERE. TOP tham số cần duy nhất khóa Id. TOP hằng có thể dùng hai khóa nếu có Id. Vẫn ghi rõ vị trí NULL cho SortKey kể cả khi lọc `IS NOT NULL`. Ví dụ `TOP (3) ... ORDER BY SortKey, Id DESC` kết thúc bằng `ORDER BY sort_key ASC NULLS FIRST, customer_id DESC LIMIT 3`.

**Sales chỉ trong `sales-v2`.** Trong [`sales::plan`](../../crates/posql-compiler/src/sales.rs), sửa đoạn cố định cho trang J sau `check_order`. Giữ ASC tường minh trong đầu vào, đúng bí danh và phép nối. [J2](../g7/workload.md) gửi `@after=20` trước `@take=2` cho `params = [2, 20]`.

```sql
SELECT o.order_id AS "OrderId", c.customer_id AS "CustomerId", c.customer_name AS "Name", COALESCE(c.sort_key, 0) AS "RankKey", o.is_paid AS "Paid" FROM ONLY public.customers AS c INNER JOIN ONLY public.orders AS o ON c.customer_id = o.customer_id WHERE o.order_id > $2::integer ORDER BY o.order_id ASC LIMIT $1::integer
```

J1 bỏ WHERE. J2 với TOP hằng 2 dùng `WHERE o.order_id > $1::integer ORDER BY o.order_id ASC LIMIT 2`, chỉ bind mốc. K1/K2 giữ `count(*)::integer` và không có ORDER BY. S1–S4 vẫn xử lý tại phiên.

## Ca kiểm thử của B

1. Trước khi sửa mã, cập nhật 13 kỳ vọng SQL trong [Customers](../../crates/posql-compiler/src/tests.rs) và một đoạn dùng chung của J1/J2 trong [Sales](../../crates/posql-compiler/src/sales/tests.rs). Chạy trên mã G7 để xác nhận sai khác đúng vị trí dự kiến. Giữ ca từ chối T-SQL chứa `ASC NULLS FIRST` trong Sales. Kiểm tra cả SQL thu được và các trường `source`, `mapping_version`, `params`, `columns` gồm tên, kiểu, thứ tự và cờ nullable.
2. Thử SQLBatch và RPC hợp lệ. Đối chiếu Customers qua `compile` và `classify` trên cả hai hồ sơ, kể cả SQL không có ORDER BY, SortKey đơn không TOP, hai khóa đảo vị trí và đổi chiều độc lập. Giữ alias cùng cột và alias chứa dấu nháy. Thử TOP 0, 1, 256, 1.000, đổi cỡ trên cùng câu, mốc NULL, tên bind lặp và hai tên có giá trị bằng nhau. TOP hằng 1.001 của Customers vẫn sinh `LIMIT 1001`. Câu thiếu TOP giữ nguyên, không thêm LIMIT ngầm.
3. Từ chối từng biến thể ORDER BY có chỉ định `NULLS FIRST` hoặc `NULLS LAST`, khóa lặp, khóa Name hay biểu thức. Thử riêng alias che khóa logic hoặc vật lý như `Name AS [iD]`, `[customer_id]`, `[SORTKEY]` hay `[sort_key]` khi sắp theo khóa tương ứng. Thử TOP tham số thiếu Id, có khóa thứ hai, NULL, âm và 1.001. Với J, thử thiếu ASC, DESC, `c.Id`, khóa phụ, sai bí danh và TOP hằng 1.001. Giữ [22 ca G6](../g6/results.md) và [24 ca G7](../g7/acceptance.md) riêng để đối chiếu bộ đếm.
4. Mỗi ca từ chối phải dừng ở B. A và D kiểm khung hợp lệ nhận 50001, không gọi executor, giữ NOCOUNT và đọc tiếp được. Tách ca Customers vượt 1.000 hàng khi thực thi, A trả 50002 và đóng phiên theo G5. Nếu sai SQL ngoài ba dòng được đổi, sai metadata, bind hoặc kết quả phân loại, dừng ghép và lưu ca tái hiện.

## DATA-08 và PLAN-08 · Bàn giao cho C và D

| Dữ liệu tổng hợp | Kỳ vọng độc lập |
|---|---|
| Customers riêng, Id 1–6, Name bằng NULL, SortKey lần lượt `[NULL, 2, 2, -1, NULL, 0]` | Chọn Id và SortKey. `ORDER BY SortKey ASC, Id DESC` trả Id `[5, 1, 4, 6, 3, 2]`. `ORDER BY SortKey DESC, Id ASC` trả `[2, 3, 6, 4, 1, 5]`. Thử thêm TOP hằng 3 ở cả hai chiều, lấy ba hàng đầu tương ứng |
| [Customers G6](../g6/workload.md) | Duyệt 2.501 khách cả hai chiều tới trang rỗng. Lặp với khóa thưa gồm INT_MIN và INT_MAX, cỡ 2. Trang đầu không dùng mốc giả. Kiểm cả TOP 0 và mốc NULL |
| [F và L của G7](../g7/workload.md) | F cỡ 2 trả các OrderId `[10, 20]`, `[25, 40]`, `[60]`, rồi rỗng. K1 bằng 5. L cỡ 256 và 1.000 lần lượt cần 11 và 4 yêu cầu J kể cả trang rỗng. K1 bằng 2.501 |
| [M · một triệu đơn](plans.md) | J1 từ đầu và J2 sau 500.000, mỗi mẫu cỡ 256 và 1.000. So đủ năm cột trên 2.512 hàng của bốn trang. C ghi riêng cây thực thi cho PLAN-08 |

C giữ [kiểm tra catalog](../../crates/posql-postgres/src/lib.rs) dưới khóa trong giao dịch chỉ đọc cho từng trang, kể cả TOP 0 và trang rỗng. Mất khóa chính, sai kiểu, sai nullability hoặc sai quyền phải chặn đọc. Khi đổi OID phải kiểm lại và chuẩn bị lại SELECT. C đồng bộ SQL độc lập trong [`sales_load`](../../crates/posql-postgres/examples/sales_load.rs) với J1/J2. D so từng ô, metadata và thứ tự qua SqlClient với danh sách kỳ vọng và PG trực tiếp, ghi phiên bản compiler cùng bộ đo. Giữ nguyên các báo cáo G6/G7 để đối chiếu.
