# ADR 0017 · Một statement cho SELECT tĩnh không đọc bảng

**Chấp nhận trong lab ngày 02-01-2027 · B và C.** [Giới hạn G9.10](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [Điều kiện thử LOAD-01](../g9.10/regression.md#bước-default--load-01).

## Căn cứ

[Executor](../../crates/posql-postgres/src/lib.rs) gọi `prepare_typed` trên từng SELECT không đọc bảng vì [cache hiện tại](../../crates/posql-postgres/src/prepared.rs) chỉ giữ SELECT có quan hệ đã kiểm. [Chẩn đoán G9.9](../evidence/g9/4d7da84/g9.9/diagnosis99.json) ghi p95 chuẩn bị câu nhỏ 2,771 ms trên 5.493 lần ở ứng viên. [Chẩn đoán G9.10](https://github.com/OrgGem/posql/blob/e48a37cf9f6da38b4a9b9e01e43e09aa97a6ab91/docs/evidence/g9/fa4b6f2/g9.10/development/load-diag.json) ghi 3,514 ms trên 4.949 lần. Cả hai tính cả làm nóng và kiểm metadata. Chi phí lặp này đáng thử loại bỏ. Các phép đo chưa xác định nguyên nhân đỉnh p95 của client trong lần chấm CI.

## Quyết định

- Mỗi kết nối PostgreSQL của profile tĩnh giữ thêm tối đa một statement cho `Source::NoTable`, mapping `MAPPING_VERSION`, không có catalog động hay quan hệ. Giữ nguyên một ô SELECT có bảng và một ô kiểm catalog. Xen kẽ hai loại SELECT không đẩy nhau khỏi cache. Giữ nguyên số ô và cách xác minh của `catalog-v1`.
- Nguồn và mapping cố định là điều kiện bắt buộc cả lúc lưu lẫn khi tra. So khớp chính xác SQL do compiler phát, kể cả alias và hằng số nguyên đã kiểm. SQL dài hơn 8 KiB không được giữ hoặc cắt. Kiểm số lượng và kiểu int4 của từng slot bằng metadata của statement. Mỗi lần thực thi vẫn kiểm kiểu đầu ra và truyền bind hiện tại, kể cả NULL.
- Giữ nguyên [SQL đối chứng](../../tests/g81_sql.py) và đường thực thi PG. Không nhận diện riêng câu của bộ đo. Không lưu giá trị bind, kết quả, quyền hay quyết định xác minh. Không ghi SQL vào log. Cache thuộc phiên và chỉ hoàn lại sau khi thực thi thành công. Lỗi, hủy future đang chạy hoặc đóng phiên đều loại bỏ statement.
- Chi phí tăng tối đa một bản SQL và một handle Rust cùng một statement phía PG mỗi kết nối tĩnh. Một ô dùng chung cho cả hai loại SELECT sẽ phải chuẩn bị lại cả hai khi luân phiên. Chưa cần danh sách nhiều ô hay thay cơ chế kiểm quyền.

## Điều kiện giữ thay đổi

Kiểm giới hạn khóa bằng Rust. Trên PG thật, đối chiếu tên trong `pg_prepared_statements` khi đổi bind, alias, đổi phiên, xen JOIN, lỗi và hủy giữa chừng. Giữ số lần chuẩn bị của [G7](../../tests/g7_load.py). Đo riêng số lần chuẩn bị và trúng theo cỡ truy vấn ở 10 client, tách phép chẩn đoán khỏi chấm điểm. Nếu không giảm số lần chuẩn bị hoặc sai dữ liệu, quyền hay vòng đời, bỏ ô bổ sung và kiểm lại trên ứng viên mới. LOAD-01 vẫn phải đạt 9/9 ở từng cấu hình theo lịch và ngưỡng gốc.

## Kiểm chứng

[Đối chiếu cùng client và fixture](../evidence/g9/e5f193e/g9.10/cache.json) bỏ 3 giây làm nóng rồi đo 8 giây ở 10 client. `fa4b6f2` chuẩn bị 2.741/2.741 câu nhỏ. `e5f193e` tái sử dụng 5.409/5.409 câu nhỏ và 5.409/5.409 câu có bảng. P95 chuẩn bị câu nhỏ là 9.519 µs trước sửa và 1 µs sau sửa. [Kiểm tra trên PG](../../crates/posql-postgres/src/sales.rs) đối chiếu trạng thái thật khi đổi tham số, phiên, alias và khi lỗi hoặc hủy. Giữ thay đổi. [Hai cấu hình LOAD-01](../g9.10/results.md#sau-review) chấm độc lập theo lịch gốc.
