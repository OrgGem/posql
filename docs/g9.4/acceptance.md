# G9.4 · Điều kiện nghiệm thu trên sáu bảng

[Giới hạn kế hoạch](../g9.4.md#giới-hạn-kế-hoạch-và-review) · [ADR 0010](../decisions/0010-g94.md) · [Dữ liệu chuẩn](cases.json) · [SQL đối chiếu PG](fixture.md) · [Khảo sát LINQ](linq.md). **Tất cả ca G9.4 qua PoSQL đang ở trạng thái chưa chạy.** Phần dưới là yêu cầu cho bản triển khai. Khảo sát LINQ, kết quả PG và [số hàng của dữ liệu đo](performance.md#dữ-liệu-tách-khỏi-ma-trận-chức-năng) chỉ xác nhận đầu vào và dữ liệu kỳ vọng.

## Khóa phạm vi và cách tính

| Bộ ca | Nghiệp vụ | Mỗi client | Ba client |
|---|---:|---:|---:|
| [R01–R03](../../tests/clients/orm/cases.json) | 3 | 10 | 30 |
| [R04–R06](../g9.2/cases.json) | 3 | 18 | 54 |
| [R07–R14](../g9.3/cases.json) | 8 | 32 | 96 |
| R15–R18 | 4 | 16 | 48 |
| R19–R22 | 4 | 16 | 48 |
| R23–R26 | 4 | 16 | 48 |
| **Format 4** | **26** | **108** | **324** |

- Đọc trực tiếp `cases` của bốn tệp theo thứ tự. Tệp đầu là mảng. Không đệ quy tham chiếu `existing`. Kiểm SHA-256 cả bốn tệp trước và sau khi chạy. Mỗi tổ hợp là một mã R và một client, phải qua mọi biến thể. Giữ đủ 78 tổ hợp kể cả khi lỗi khởi tạo. Trạng thái gồm đạt, trượt, bị chặn và chưa thử.
- Dùng EF Core SQL Server 10.0.6 với LINQ, Dapper 2.1.66 cùng Microsoft.Data.SqlClient 6.1.8 và Tedious 18.6.1 trên Node.js. Khóa SDK và lockfile như [G9.3](../g9.3/runbook.md). Cấu hình MARS tắt, dữ liệu tổng hợp, TLS hai chặng và role PG chỉ đọc. Dùng hai bộ dữ liệu [3 và 9 khách](fixture.md#cách-dựng-và-kiểm-độc-lập) với cấu trúc, quyền và catalog giống nhau.
- Qua `ToListAsync` hoặc lời gọi thực thi tương ứng. D bắt DbCommand thật bằng interceptor, đối chiếu kiểu, thứ tự, một lần thực thi và đủ toán tử ở server. Cấm `AsEnumerable` để tự JOIN, tính nhóm tại client, chia thành nhiều truy vấn hoặc thay LINQ bằng SQL tay. Dapper và Tedious dùng tham số int tường minh với SQL tương đương. Độc lập lấy kết quả kỳ vọng từ tệp đã khóa.
- So từng trường, thứ tự khóa và số lần lặp. R22–R26 so đa tập. Mỗi client theo fixture phải kiểm 223 hàng, 26 tập rỗng, trong đó phần mới có 137 hàng và 13 tập rỗng. Số đếm chỉ là kiểm chéo. Không cộng lần chạy lại, image, format cũ, bài âm hoặc SQLBatch bổ sung vào 324 ca.

## Metadata và tham số

`?` là cờ có thể NULL theo hợp đồng PoSQL. Đối chiếu tên chính xác và thứ tự ở [queries](cases.json), không chỉ kiểu DTO. R19 cần đo giá trị bằng byte TDS, PG numeric và ứng dụng. SqlClient có thể dùng `SqlDecimal` để đọc miền lớn. Chỉ kiểm EF và Tedious với các giá trị phù hợp khả năng biểu diễn của client. Không dùng Number để chứng minh 38 chữ số.

| Mã | Cột từ trái qua phải | Chứng minh thêm |
|---|---|---|
| R15 | int, int, int, int, bigint, decimal(12,2) | SKU min/max trong biên thử riêng và giá trị vượt miền an toàn JS, tiền âm, thứ tự khóa ghép |
| R16 | int, int? | Khách không có đơn và tập rỗng |
| R17 | int, int, int, int?, int?, decimal(12,2)? | PaymentId 103 có Amount NULL. Cả hai NULL khi không có payment. RegionId đọc từ Regions |
| R18 | int, int? | PriorId khác OrderId, cùng OID, khác occurrence |
| R19 | int, int, decimal(38,2), int?, int? | COALESCE giữ hai tổng có giá trị, MIN/MAX nullable theo hợp đồng |
| R20 | int, int? | COUNT(*) nullable theo G9.2, kiểm giá trị và kiểu trong HAVING |
| R21 | int?, decimal(38,6)? | Nhóm có khóa NULL, nhóm chỉ chứa tiền NULL, cột Mean có 6 chữ số phần lẻ |
| R22–R26 | int? | R22 tên RegionId. R23–R26 tên PreviousOrderId dù đổi alias bên phải |

Cả 48 ca mới của mỗi client dùng một tham số dữ liệu RPC int `@n` khi thực thi theo [mẫu](linq.md). Kiểm riêng ordinal, tên, TYPE_INFO, kích thước và giá trị trong lab với dữ liệu tổng hợp. R19 có ba slot PG theo thứ tự hằng 0 int, 0.0 decimal(38,2), `@n` int. R23–R26 dùng lại một slot cho hai tham chiếu. Đối chiếu metadata trước hàng đầu kể cả khi rỗng, tổng hàng, thông điệp kết thúc và dọn phiên. Tách những gì quan sát từ byte, API và bộ đếm gateway.

## Nhóm kiểm bắt buộc ngoài ma trận

| Mã · chủ trì | Thiết lập và phép thử | Điều kiện qua |
|---|---|---|
| BASE-94 · D | Chạy `python3 docs/g9.3/verify.py` ở checkout sạch `1ebeec6`. Giữ Release G9.3 có SHA-256 `eb4b174dbfe62a6eb6209b1b30a80f6949da2ab940db13aac6cf282e2c9f3d34`. Phát lại 180 ca và phân loại 144 ca mới trên format 3. Tách SELECT mới dùng bảng đã đăng ký khỏi lỗi thiếu bảng | Cũ 180/180. Ghi đúng tầng từ chối của từng ca mới, kể cả nếu một lệnh bất ngờ chạy được. Kiểm riêng format 3 trước và sau nâng binary |
| MAP-94 · B/C | Kiểm format lạ, ID trùng, sai kiểu, thiếu PK, sai thứ tự khóa ghép, FK ngược, FK chưa validate, self FK giả, đổi đích và CHECK sai cột. Đổi tên vật lý các bảng mới, có dấu chấm và khoảng trắng | Không nghe TDS nếu cấu hình hoặc PG sai. Tệp sai không thay snapshot. Đổi tên bằng cấu hình đã kiểm rồi restart, cùng binary vẫn 324/324. Digest cũ giữ nguyên |
| JOIN-94 · B/D | Thêm RIGHT, FULL, hướng đảo, hai alias tự nối, ON so với WHERE, cột mơ hồ, bảng không có quan hệ, cạnh bị OR vô hiệu hóa, hai sản phẩm cùng Label khác ID | RIGHT của Orders và Payments giữ đủ 8 payment. FULL có 11 hàng, hai loại khóa thiếu. ON có 7 hàng, WHERE có 2 theo [phép kiểm PG](fixture.md#kết-quả-khảo-sát-ngày-26-12-2026). Kiểm cờ NULL trên cả cây phía trái với RIGHT. Tách ca đổi Label khỏi dữ liệu chính |
| META-94 · A/D | SQLBatch và RPC, lời gọi thiếu hoặc trùng bind, cùng tên khác kiểu giữa hai nhánh, khai báo đúng nhưng dữ liệu NULL. Dùng lại phiên sau lỗi. Kiểm vector COLMETADATA, ROW, DONE, DONEINPROC, DONEPROC, NOCOUNT bật và tắt | Một bộ kết quả mỗi lần, không phát token giữa hai nhánh set. Schema giống nhau khi rỗng, khi đổi bind và khi có hàng. Sai lệnh đủ khung trả 50001 trước executor, lệnh sau còn dùng được. Khung mất đồng bộ phải đóng phiên |
| AGG-94 · B/C | GROUP BY sau JOIN, nhóm NULL, nguồn rỗng có và không GROUP BY, COUNT(cột), MIN/MAX, CAST, tổng âm, HAVING dùng aggregate không chiếu. Cột ngoài khóa nhóm trong biểu thức hoặc ORDER BY. Dùng hơn 1.000 hàng đầu vào nhưng ít nhóm | COUNT(*) và COUNT(x) phân biệt đúng. Nhóm rỗng không sinh hàng. Tổng toàn cục rỗng trả một hàng. AVG(int) của −2 và −1 bằng −1. AVG decimal thử cả hai dấu và cận đúng nửa. Tràn sum, count, kiểu trả về hoặc tràn trước khi chia phải lỗi, không wrap. Kiểm biên COUNT bằng mô phỏng có nhãn nếu không dùng hơn 2³¹ hàng |
| SET-94 · B/C | Hai nhánh có NULL, trùng trong và giữa nhánh, một hoặc hai nhánh rỗng, tên cột khác nhau, widening nguyên, sai số cột, kiểu không tương thích, alias nhánh ngoài phạm vi. Thử ORDER BY ở gốc theo nhãn bên trái và hơn 1.000 hàng trùng ở từng nhánh | UNION ALL giữ bội số. Ba phép còn lại loại trùng theo hàng. EXCEPT giữ đúng chiều. Không đẩy LIMIT xuống nhánh. ORDER BY cục bộ và xâu nhiều toán tử bị từ chối. Kiểm nullable bất đối xứng khi bên trái bắt buộc và bên phải nullable |
| LIMIT-94 · A/B | Kiểm đúng cận và vượt một đơn vị với 6 nguồn, 5 JOIN, 8 khóa nhóm hoặc sắp xếp và các [ngân sách toàn câu](../decisions/0010-g94.md#quy-tắc-phân-giải-và-kết-quả). Chia bind và nút giữa hai nhánh. Thử truy vấn lồng, phép toán ngoài danh sách, cột ẩn trong ON, WHERE, HAVING và ORDER BY | Hợp lệ ở cận, vượt cận trả 50001 và không làm tăng số lệnh tới PG. Kiểm tại tầng riêng khi một giới hạn khác chặn trước. Giữ 50002 cho vượt trần kết quả. Tái kiểm literal −2147483649 và CASE dùng cột nullable |
| PG-94 · C | Dùng hai phiên đọc đồng thời, viết hai lệnh SELECT có thứ tự bảng ngược nhau. Đổi OID khi phiên còn sống, gỡ SELECT hoặc cấp quyền ghi gián tiếp. Tạo bảng con kế thừa với hàng riêng. Thử sai khác chỉ ở nhánh không trả hàng. Kiểm mô tả giả trong Rust | Mỗi bảng vật lý khóa một lần, cùng thứ tự. Dùng ONLY cho mọi nguồn. Đối chiếu PK, FK, CHECK, OID, attnum và typmod trước metadata. Catalog đang sai thì /ready 503, sửa xong 200. Không nhận dữ liệu từ bảng con |
| CACHE-94 · C | Cùng phiên đổi giá trị, NULL cùng kiểu, rồi đổi thứ tự alias, nhánh, phép nối, kiểu, cột phụ thuộc, epoch hoặc OID. Dùng cùng SQL có độ dài vượt mức cache | Quan sát hit hoặc prepare lại theo khóa. Không tái dùng sai schema, không bỏ kiểm quyền. Statement theo phiên, không cắt SQL để cache |
| LIVE-94 · A/C | Lặp lịch [G9.3](../g9.3/results.md#hành-vi-và-bằng-chứng-ngoài-ma-trận) trên format 3 và 4. Bật và tắt reload, thêm hoặc đổi tên cột, thử đổi đồ thị và format, giữ reader đang chạy. Hủy khi đợi khóa, đang gom nhóm và đang truyền hàng | Nạp hợp lệ chỉ tăng epoch sau COMMIT, metadata phiên cũ ổn định. Nạp lỗi giữ snapshot, đổi PK/FK bị chặn. ATTENTION, ngắt và SIGTERM hủy đúng lệnh. Không còn giao dịch, khóa hoặc phiên sau dọn |
| STREAM-94 · A/C | 1.000/1.001 hàng ở JOIN và UNION ALL. 1 MiB ROW trừ, đúng, cộng một byte. 32 cột, client chậm, lỗi trước và sau hàng đầu, NOCOUNT hai trạng thái | Không báo thành công khi đã gửi một phần. Lỗi 50002 đóng TDS, rollback hoặc loại kết nối PG. Client bỏ kết quả dở, phiên độc lập đọc được |
| BACK-94 · D | SIGTERM khi truy vấn đang giữ phiên, kiểm ngừng nhận mới và thoát. G9.3 thử format 4 rồi khởi động với format 3 trên cùng database. Lặp cả hai bộ dữ liệu | G9.3 từ chối format 4. Format 3 sẵn sàng và đọc đúng 180/180. Băm dữ liệu, OID và thời điểm khởi động PG giữ nguyên từng bộ, không xóa ba bảng mới |
| LAB-94 · D | Chạy lịch S0–S6 và khóa mã theo phần dưới | Có thể kiểm lại độc lập từ clone sạch, mọi sai lệch được giải thích |

## BENCH-94 từ S0

Bộ đo Rust có [lịch riêng](bench.toml) và [quy tắc so sánh](performance.md). Các mã JOIN-94, AGG-94, SET-94, CACHE-94 và STREAM-94 phía trên chỉ tính kết quả chức năng. Không tính số lượt BENCH-94 vào bất kỳ mẫu số nào trong ma trận.

| Mốc | Điều kiện bàn giao BENCH-94 |
|---|---|
| S0 | D kiểm lịch đúng 9 lượt nhanh và 66 lượt so sánh gồm cả hiệu chuẩn và PG trực tiếp. Chạy trên ca đã qua chức năng, ghi phiên bản, mẫu, số hàng, dọn phiên và thử từ chối sai hash. Tách mốc format 3 và 4 |
| S1–S4 | Kiểm cả nhóm nghiệp vụ, rồi chạy profile tương ứng cho các ca đã mở. Đối chiếu PG trước khi so cặp. Giữ nguyên nhãn lần đầu `initial`, không gán đạt hồi quy cho ca chưa có đối chứng tương đương |
| S5 | Thử ngắt và phục hồi đúng nhóm, mất mẫu và trộn SHA. Đối chiếu từng tầng trong lượt chẩn đoán. Kiểm giới hạn kết quả, không cắt đầu vào |
| S6 | D tái tạo lịch đủ, tính lại báo cáo cả ba profile từ hồ sơ cùng ứng viên. Lưu kết quả và công việc còn mở trong [thư mục riêng](performance.md#bằng-chứng-và-khả-năng-tiếp-tục) |

Dừng ghép khi phép đo phát hiện sai kết quả, vi phạm quyền, hủy không đúng hoặc còn tài nguyên. Cảnh báo p95 cần điều tra, không tự động làm trượt ca chức năng. Hồ sơ chưa đủ hoặc hiệu chuẩn không ổn định phải giữ BENCH-94 mở. Không tuyên bố hoàn thành cả kế hoạch nếu chưa bàn giao phần đo.

## Hồ sơ và quyết định qua mốc

1. D chốt SHA và working tree sạch. Rust 1.95.0 với `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, `cargo test --locked --workspace --all-targets --all-features` và doctest. Duy trì [53 bước](../../tests/g81_checks.py) gồm Python, test có fixture riêng, hồi quy và image. Dùng feature `catalog-lab` để gọi các ca PG-92, PG-93 và PG-94 đích danh. Không tính ignored là đạt nếu thiếu lượt fixture.
2. Chạy lại hai hồ sơ tĩnh và format 1, 2, 3 tương ứng 30, 84, 180 ca. Kiểm 5 câu LINQ cũ và raw riêng. Format 4 chạy 324 ca và mọi nhóm bên trên. Chạy theo từng bước, rồi chạy lại đủ trên ứng viên S6. Số liệu thử từng luồng không thay thế bản ghép.
3. Theo [hướng dẫn nền](../g9.3/runbook.md), kiểm dung lượng Docker trước khi build. Dừng ở `seal`, không chạy `screen`. Dùng hai ID source và offline từ manifest, mỗi image kiểm cả bốn format, thư mục cấu hình chỉ đọc, TLS, readiness và dừng sạch. Chỉ `--resume` sau lỗi môi trường khi không đổi nguồn hoặc đối chứng, lưu cả lần trượt.
4. Lưu `docs/evidence/g9/<sha>/g9.4/` với `manifest.json`, `matrix.json`, `joins.json`, `aggregates.json`, `sets.json`, `guards.json`, `reload.json`, `back.json` và `images.json` nối sang `regression/`. Mỗi ca có ID, client, phase, kỳ vọng, hàng đã kiểm, kiểu và NULL, token, lỗi, số phiên sau dọn. Ghi UTC, phiên bản, băm binary, SHA runner, lockfile, TOML, digest, DDL và dữ liệu chuẩn. Không lưu khóa, dữ liệu ứng dụng, mật khẩu hoặc chuỗi kết nối.
5. D bổ sung công cụ xác minh ngoại tuyến trên bản triển khai. Kiểm thử âm bằng bản sao thiếu ca, sai hash và đổi ID image. Từ clone sạch phải xác minh được mã, số ca, sổ lần thử và manifest. Thay code sản phẩm thì khóa SHA và kiểm lại. Nếu chỉ thay quan sát, ghi rõ hai SHA và lặp mọi nhóm bị ảnh hưởng trên cùng binary.
6. Chưa qua mốc chức năng nếu còn ca trượt, bị chặn, thiếu bằng chứng, gộp sai SHA hay có review chặn chưa giải quyết. Không đổi mẫu số sau khi chạy. Giữ riêng trạng thái review chưa có phản hồi. Tiếp tục hoãn PERF-08, staging 0/11 và đối chứng SQL Server.
