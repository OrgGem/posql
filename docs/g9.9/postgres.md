# G9.9 · Luồng C kiểm chứng biểu thức và thực thi PostgreSQL

## Giới hạn kế hoạch và review

- **Phạm vi** — C99.1–5 theo [G9.9](../g9.9.md#giới-hạn-kế-hoạch-và-review) và [ADR 0015](../decisions/0015-g99.md). Adapter Rust kiểm một SELECT trên một bảng hoặc một INNER/LEFT JOIN theo FK đã khai báo. Giữ các đường v8 và giới hạn độ sâu khối cũ.
- **Nhánh** — `g99/c-postgres` từ `plan/g9.9@8a3941d5f40a4b7530a546b4856f6c9014294303`. Đọc `review/g99/c-postgres`. Xem [bàn giao C](../streams/c-postgres.md#bàn-giao-g99) để phân biệt kết quả riêng của C với nghiệm thu trên `g99/integration` do D phụ trách.
- **Giới hạn** — Bảy bảng tổng hợp trên PostgreSQL 17.12 qua TLS, quyền `posql_reader`. Chưa đối chiếu SQL Server hoặc ứng dụng thật. Hoãn PERF-08 và 207 đường. Staging mở 0/11.

## PG-99 · Kiểm tra theo giai đoạn

| Thời điểm | Kiểm tra tại `crates/posql-postgres/src` |
|---|---|
| Trước BEGIN mới | [Session::execute](../../crates/posql-postgres/src/lib.rs) chờ dọn giao dịch trước. [valid_plan](../../crates/posql-postgres/src/catalog.rs) kiểm snapshot, epoch, hình dạng quan hệ, miền bind và giới hạn 32 slot, 32 cột, 256 phụ thuộc. |
| Trước BEGIN mới | [read::valid_shape](../../crates/posql-postgres/src/catalog/read.rs) giới hạn 128 nút, sâu 16 và 8 khóa sắp xếp. Mỗi nút con phải đứng trước cha, chỉ được dùng một lần. [valid_route](../../crates/posql-postgres/src/catalog/read/scalar.rs) so `RelationPlan::expression_read` với sự hiện diện của phép mới trong `ReadProof`, kể cả khi chỉ WHERE có phép tính. Kiểm gốc chiếu và nhãn, chặn trộn đường mới với v8, phân trang hay khối con. |
| Trong giao dịch chỉ đọc | `begin_locked` lấy khóa theo thứ tự cố định. Kiểm quyền, PK/FK, miền giá trị, kiểu, typmod và khả năng NULL của cột thật. Với bind, dùng `force_generic_plan` như v8. |
| Sau khi xác minh nguồn dưới khóa | [read::verify](../../crates/posql-postgres/src/catalog/read.rs) tự suy lại kiểu, khả năng NULL và vai trò slot theo từng toán hạng. Kiểm thứ tự gặp đầu tiên qua SELECT, ON, WHERE, ORDER BY. Đối chiếu cả cột ẩn, bù NULL sau LEFT JOIN và đủ PK của nguồn gốc cùng phía có thể nhân hàng. |
| Trước khi đọc hàng PG | Đối chiếu RowDescription theo vị trí kể cả tập rỗng. Cột trực tiếp cần đúng OID và attnum. Biểu thức cần hai trường nguồn trống. `check_types` kiểm kiểu và typmod. [Codec](../../crates/posql-postgres/src/codec/numeric.rs) kiểm thêm scale, miền hệ số và chữ số dư khi có dữ liệu. |

C suy kiểu độc lập với B nhưng dùng chung mô hình lõi và catalog. Kiểm cây không chứng minh SQL bất kỳ tương đương cây. Nếu thay đồng thời phép toán và chứng cứ mà vẫn giữ đúng kiểu, cần đối chiếu giá trị. [Lab Rust của C](../../crates/posql-postgres/src/catalog_lab/expressions.rs) dùng truy vấn riêng qua compiler và so với các hàng kỳ vọng viết tay hoặc tính bằng số nguyên. [Đối chứng PG viết riêng](reference.rs), [40 lệnh EF](commands.jsonl) và [tám câu T99](tsql.json) thuộc bộ kiểm của D.

## META-99 · Kiểu và giá trị

- R63–66 giữ Price gốc, DATEPART và DATEDIFF(day) trả `int4`, CONVERT hoặc CAST từ `timestamp(3)` trả `date`. C kiểm năm 1 và 9999, ngày nhuận, NULL và hai thời điểm cách 1 ms qua nửa đêm theo cả hai chiều ở UTC và Asia/Ho_Chi_Minh.
- R67–69, R72 và T99 dùng `decimal(12,2)`. Cộng hoặc trừ hai giá trị cho `(13,2)`, nhân cho `(25,4)`. Nhân trực tiếp với int cho `(23,2)`. Ca `3 × 0.10` phân biệt `0.3000` khi CAST tường minh với `0.30` khi nhân int. C kiểm hai biên int32 và bình phương `9999999999.99` bằng hệ số `i128`.
- R70–71 dùng COALESCE với hằng `0.0` có slot riêng `numeric(1,1)`. Kết quả `(12,2)` luôn có giá trị. C phân biệt đơn thiếu thanh toán, Amount NULL và nhiều thanh toán cùng đơn bằng khóa.
- B ép kiểu tại từng phép decimal mới. C yêu cầu typmod đầu ra `4 + (p << 16) + s`. Ngoại lệ `-1` của COALESCE cũ không áp dụng cho `DecimalCoalesce`. Chín ca bỏ cast, đổi scale hoặc đổi kiểu phải bị chặn ngay cả khi không có hàng.

## CACHE-99 và SNAP-99

[Cache](../../crates/posql-postgres/src/prepared.rs) giữ tối đa một SELECT mỗi phiên. C kiểm đổi giá trị bind và đổi dữ liệu trên cùng statement, ghi nhận bốn lượt generic và 0 custom cho truy vấn thanh toán. Thay OID bảng hoặc riêng attnum của Quantity ẩn từ 4 sang 6 buộc prepare lại. Quyền và nguồn được kiểm lại cả khi trúng cache.

[Phiên chủ lab](../../tests/clients/orm/pg99.py) lần lượt thu SELECT, cấp thừa quyền ghi, đổi typmod số, đổi độ chính xác thời gian, đặt FK chưa xác thực và đảo PK. Mỗi thay đổi phải làm probe và hai lần đọc rỗng thất bại. Khôi phục xong phải đọc lại được.

C kiểm epoch sai và chặn nạp nóng khác định dạng hoặc khác tên bảng vật lý. Khi đổi bảng thành `"Lines99"`, tạo snapshot và phiên mới. Hai phiên bác kế hoạch của nhau. Mở lại phiên v8 trên cùng dữ liệu, kiểm đọc Price và từ chối R69. D kiểm quay lui bằng binary trên bản ghép.

## LIFE-99 · Kiểm theo vòng đời

[Review C98](https://github.com/OrgGem/posql/blob/cf8d9d10a14171bcc65ac3e221bee31d71135240/REVIEW.md) nêu giới hạn khi chỉ quan sát lúc rỗi. [Chốt đồng bộ Rust](../../crates/posql-postgres/src/transaction.rs) chỉ có trong test bật `catalog-lab`. Toàn bài PG-99 có 53 mốc, gồm cả thay dữ liệu và kiểm quyền.

1. Khi đã khóa hoặc kênh hàng đầy, phiên chủ kiểm đúng PID và thử `ACCESS EXCLUSIVE NOWAIT` riêng trên Orders và Payments. Cần nhận `55P03` lúc reader giữ khóa và lấy được khóa sau khi dọn.
2. Khi phiên chủ giữ khóa, thử hủy truy vấn qua TLS với timeout PG đã tắt. Chạy riêng ca timeout 2 giây. Kiểm 1.000/1.001 hàng, mất bên nhận và hủy future khi kênh đầy.
3. Giữ tác vụ rollback tại `PENDING`. Hai lần chờ đọc tiếp bị hủy khi lệnh vẫn chưa thể bắt đầu. Nhả chốt, đợi `CLEANED` trước BEGIN kế tiếp. Kết thúc bài phải còn 0 phiên reader.

[Hồ sơ ngoại tuyến](../../tests/clients/orm/verify_c99.py) ghi SHA, băm đầu vào, kết quả tổng hợp và thứ tự mốc. Hàng và metadata được kiểm trực tiếp trong Rust. Cờ `--mutations` thử bỏ hoặc lặp CLEANED, đưa BEGIN lên sớm, sửa băm và bỏ ca quyền. Bằng chứng chỉ bao phủ các thứ tự đã ép trong lab. A kiểm riêng ATTENTION, ACK và token trên TDS.

## Bàn giao và LOAD-01

D chạy lại theo [lệnh bàn giao](../streams/c-postgres.md#bàn-giao-g99) trên SHA tích hợp. [REG-98 còn mở ở cấu hình mặc định](../g9.8/results.md#load-01). Giữ phép đo mặc định 1/4 giây làm nóng/đo, ba lượt cho mỗi mức 1/5/10 client, chênh lệch p95 truy vấn nhỏ tối đa 10 ms từng lượt. Ghi riêng CI 3/8 giây. Bộ kiểm chức năng PG-99 không chấm hiệu năng.
