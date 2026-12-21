# G4 · Truy vấn đọc Customers trong lab

**Mục tiêu.** Lấy danh sách khách hàng trong khoảng mã nửa mở, có thể lọc theo tình trạng thiếu khóa sắp xếp. Các kết quả dưới đây được tính từ dữ liệu tổng hợp. Chưa có bộ SQL ứng dụng theo Q-01 hoặc ánh xạ thực tế theo Q-03. Xem [phiếu đầu vào](inputs.md) và [điều kiện nghiệm thu](acceptance.md).

## Đầu vào cho B, C và D

Chạy trước bước thay đổi dữ liệu của `tests/smoke.py`. Dùng database logic Sales và ánh xạ tĩnh `customers-v1` của [hợp đồng](../contracts.md). Các hàng có thứ tự cột Id, Name, SortKey.

| Id · int | Name · nvarchar(50) | SortKey · int |
|---|---|---|
| 1 | NULL | NULL |
| 2 | Huế | 2 |
| 3 | Đà Nẵng | 1 |

### APP-04 · Tác vụ đọc theo khoảng

Câu gốc dùng RPC `sp_executesql` với hai tham số `int`. Phần lọc bổ sung trong bảng được đặt ngay trước ORDER BY.

```sql
SELECT Id, Name FROM dbo.Customers
WHERE @lo <= Id AND Id < @hi
ORDER BY Id
```

| Biến thể | @lo | @hi | Lọc bổ sung | Các hàng mong đợi theo thứ tự |
|---|---:|---:|---|---|
| Khoảng [1, 3) | 1 | 3 | Không | (1, NULL), (2, Huế) |
| Không có cận trên xác định | 1 | NULL | Không | 0 hàng, giữ schema |
| Thiếu khóa | 1 | 3 | `AND SortKey IS NULL` | (1, NULL) |
| Có khóa | 1 | 3 | `AND SortKey IS NOT NULL` | (2, Huế) |

Client phải đọc được Id kiểu Int32, Name kiểu String có thể NULL. Với `@hi = NULL`, so sánh `Id < @hi` không đúng với hàng nào. SQLBatch `SELECT Id FROM dbo.Customers WHERE SortKey IS NULL ORDER BY Id` phải trả đúng Id 1.

### SQL-04 · Plan và từ chối

B gán vị trí tham số theo lần xuất hiện đầu trong biểu thức, kể cả khi client gửi `@hi` trước `@lo`. Câu gốc với hai cận 1 và 3 phải sinh plan có `params = [1, 3]`, không nhúng giá trị vào SQL. Một tên lặp lại chỉ chiếm một vị trí.

```sql
SELECT customer_id AS "Id", customer_name AS "Name"
FROM ONLY public.customers
WHERE $1::integer <= customer_id AND customer_id < $2::integer
ORDER BY customer_id ASC NULLS FIRST
```

| Nhóm | Phạm vi hoặc kết quả |
|---|---|
| Nhận | So sánh int nối bằng AND, nhóm điều kiện trong ngoặc, kiểm tra IS NULL và IS NOT NULL trên SortKey |
| Từ chối | `WHERE Id > 1 OR SortKey IS NULL`, NOT ngoài IS NOT NULL, `SortKey = NULL`, điều kiện trên Name, cột lạ, thiếu bind |
| Từ chối toàn yêu cầu | Chỉ một nhánh AND chưa hỗ trợ cũng chặn toàn bộ lệnh. Giữ nguyên các ca từ chối ghi, hint và nhiều statement của [G3](../acceptance.md) |

D xác minh mã lỗi 50001 và số lần thực thi statement bị từ chối trên PG bằng 0. B kiểm tra riêng việc không tạo plan. Xem [kết quả ghép qua driver](results.md) để đối chiếu mã lỗi, số dòng và lần thực thi.

### MAP-04 · Lệch ánh xạ

Mọi plan tra bảng có `reads_customers = true` và `mapping_version = "customers-v1"`. C kiểm tra cả SortKey khi cột này chỉ nằm trong WHERE. Dùng bản PG tạm để thử đổi kiểu SortKey rồi khôi phục. Nếu phiên bản plan sai hoặc kiểu không khớp, C phải từ chối trước khi trả dữ liệu. Thử thêm trường hợp mất khóa chính, cấp dư UPDATE ở cấp cột và tạo bảng con kế thừa có Id trùng. Hai thay đổi đầu phải chặn đọc. Với bảng con, chỉ đọc bảng gốc và trả đúng kết quả ở trên. Khi mở phiên mới sau khôi phục, đọc lại đủ dữ liệu gốc.

## Tái hiện và bàn giao

Chạy `cargo test --locked -p posql-compiler` ở thư mục gốc. Xem `crates/posql-compiler/src/tests.rs` để kiểm tra bind đảo thứ tự, giá trị biên int, NULL, tên trong ngoặc vuông, chú thích và nhóm điều kiện bị từ chối. Tham chiếu [bàn giao B4](../streams/b-compiler.md) để biết phạm vi đã kiểm chứng.

Khi có tác vụ thực, D gắn mã từng mẫu đã lọc và cung cấp thứ tự gửi, thiết lập phiên, tham số có kiểu, mức bắt buộc và kết quả chuẩn được chủ ứng dụng duyệt. B phân loại từng mẫu và ghi sai khác. B và C chốt ánh xạ, quyền, collation trước khi mở rộng. Bất kỳ bước bắt buộc chưa hỗ trợ hoặc thiếu kết quả đối chiếu đều chặn nghiệm thu ứng dụng.
