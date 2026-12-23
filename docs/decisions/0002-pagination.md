# ADR 0002 · Phân trang theo khóa Id

**23-12-2026 · Đề xuất cho G6.** B đề nghị, A/C/D cùng rà soát trong [CHG-004](../coordination.md). Hợp đồng đang dùng vẫn là [v0.4](../contracts.md).

## Bối cảnh

Mỗi kết quả bị giới hạn 1.000 hàng và 1 MiB. Một SELECT trả quá giới hạn có thể đã gửi nhiều hàng trước lỗi 50002. Client cần duyệt một tập lớn hơn và nhận biết trang nào hoàn tất. G5 đã có `TOP (256)`, điều kiện `Id > @last` và khóa chính Id không NULL trong `customers-v1`.

## Các phương án

| Phương án | Lợi ích | Chi phí và giới hạn |
|---|---|---|
| TOP hằng và Id cuối | Dùng được trên G5, thuận tiện quay lui | Mỗi cỡ trang thay đổi văn bản SQL, cần quản lý các mẫu cố định |
| TOP tham số và Id cuối | Cùng một mẫu truy vấn cho nhiều cỡ trang, giữ giới hạn tài nguyên | Client phải giữ mốc. Không thể nhảy thẳng đến số trang tùy ý |
| OFFSET và FETCH | Biểu diễn được số trang tùy ý trên dữ liệu ổn định | Phải xét chi phí bỏ qua hàng, biến động vị trí và cách parser xử lý tham số |
| Tăng giới hạn hoặc giữ cursor ở server | Ít việc hơn ở client | Tăng ngân sách mỗi phản hồi hoặc kéo dài vòng đời tài nguyên PG qua nhiều request |

**Kiểm tra khả thi.** Với `sqlparser` 0.64.0 đã khóa và `Parser::parse_sql(&MsSqlDialect {}, sql)`, thử SELECT từ dbo.Customers theo Id. `TOP (@take)` cho `TopQuantity::Expr` chứa một Identifier. `TOP (@take+1)` cũng parse được thành biểu thức nhị phân, cần từ chối ở compiler. `OFFSET 0 ROWS FETCH NEXT 10 ROWS ONLY` parse được. Khi thay hai số bằng `@skip` và `@take`, parser báo `Expected: a concrete value, found: @take`. Đây là thử nghiệm parser độc lập. G5 vẫn từ chối TOP tham số và OFFSET.

**Đối chiếu SQL phía PostgreSQL.** Ngày 23-12-2026, dùng PostgreSQL 17.12 tạm và quyền SELECT. Nạp [bảng mẫu](../g6/workload.md), dùng PREPARE cho trang đầu với một int4 và trang sau với hai int4 theo thứ tự cỡ trang rồi Id cuối. EXECUTE từng trang đến khi rỗng, đối chiếu Id và Name với danh sách tạo độc lập. Cả hai chiều trên 2.501 hàng đều đúng, lần lượt 158, 11 và 4 request với cỡ 16, 256 và 1.000. Hai chiều trên sáu khóa rời rạc gồm hai biên int32 đều đúng với cỡ 2. Tám phép thử này chỉ kiểm tra SQL tham chiếu. Phần gateway, TDS và SqlClient vẫn chờ triển khai và nghiệm thu G6.

## Lựa chọn đề nghị

Thử TOP tham số với [hai mẫu theo Id](../g6/workload.md) trên RPC. Dùng khóa cuối đã xác minh cho trang sau. Khóa có thể âm hoặc không liên tiếp. Không cộng hoặc trừ 1. Dùng SQL có tham số kiểu int4, không thay chữ trong câu lệnh. Trước khi ghép, xác minh giới hạn ở B và khả năng tái sử dụng statement ở C. Giữ nguyên vị trí kiểm tra quyền của từng request và cách đóng phiên.

Mỗi trang thấy dữ liệu đã commit theo truy vấn riêng. Không bảo đảm cùng ảnh chụp dữ liệu trong cả chuỗi. Nếu ứng dụng cần ảnh chụp nhất quán, nhảy trang hoặc sắp theo khóa khác, ghi nhận trong Q-01 và đánh giá lại. Khi quay lui, ngừng mẫu mới tại client rồi chuyển về các mẫu hằng đã kiểm trên G5. Xem [BACK-06](../g6/acceptance.md).
