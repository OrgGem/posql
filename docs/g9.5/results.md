# G9.5 · Kết quả bản ghép Rust

[Giới hạn](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [Lệnh tái hiện](runbook.md) · [Kiểm ngoại tuyến](verify.py) · [Tra cứu số đo](comparisons.md) · [Bàn giao A–D](../status.md#bàn-giao-g95)

**27-12-2026 · Đạt chức năng trong lab.** Bản ghép `7aa2d043d799a3e57eb1d04296e0291c6c6b6cc7` đã chạy đủ 34 nghiệp vụ qua EF Core LINQ, Dapper và Tedious. Dapper và Tedious còn gọi được hai truy vấn CTE không đệ quy. **BENCH-95 còn mở.** G9 vẫn còn [các giới hạn đọc](acceptance.md#quyết-định-về-ma-trận-g9). Chưa kiểm ứng dụng thật hoặc đối chứng với SQL Server. Hoãn PERF-08, `screen` và 207 đường. Staging mở 0/11.

## Phạm vi đã kiểm

- **Format 5** thêm EXISTS, NOT EXISTS, IN và NOT IN với truy vấn con, biểu thức vô hướng trên miền đã duyệt và chuỗi một hoặc hai CTE. Bản dịch dùng cây đã phân giải, kiểm nguồn gốc tới bảng vật lý, chỉ phát SQL có tham số trong phạm vi [ADR 0011](../decisions/0011-g95.md).
- **EF Core LINQ** sinh lệnh trên schema có sẵn. EF Core và Dapper dùng chung SqlClient. Tedious kiểm đường TDS độc lập. 34 nghiệp vụ × 3 client cho 102 tổ hợp. Có 140 bộ đối số mỗi client, 288 hàng và 35 tập rỗng mỗi client. Tổng cộng 420/420 lần đọc, 16/16 ca CTE được tính riêng. Không tính CTE là SQL do LINQ sinh.
- **Cấu hình** cho phép thêm Shipments, FK và ánh xạ tên vật lý bằng TOML sau khi quản trị viên tạo bảng và cấp quyền ở PG. Dừng và khởi động lại cùng binary khi thay đồ thị. SIGHUP chỉ áp dụng các thay đổi tương thích. Không cấp quyền ghi hoặc DDL qua TDS.
- **Giới hạn** giữ một phiên TDS trên một kết nối PostgreSQL, chế độ chỉ đọc, trần 1.000 hàng và 1 MiB ROW. Lỗi tại hàng 1.001 có thể đến sau khi client đã thấy hàng. Phải bỏ kết quả dở. Chưa hỗ trợ mọi tổ hợp JOIN, CTE và truy vấn lồng, MARS, thao tác ghi, giao dịch của client hoặc thủ tục tổng quát.

## Hồ sơ chức năng

[Manifest](../evidence/g9/7aa2d04/g9.5/manifest.json) lưu SHA nguồn, công cụ và tệp. Dùng Rust 1.95.0, PostgreSQL 17.12, EF Core 10.0.6, Dapper 2.1.66, SqlClient 6.1.8 và Tedious 18.6.1. Hai chặng dùng TLS trong lab.

| Nhóm | Kết quả và hồ sơ |
|---|---|
| BASE-95 | 324/324 trên [G9.4](../evidence/g9/7aa2d04/g9.5/original94.json) và [G9.5 format 4](../evidence/g9/7aa2d04/g9.5/matrix.json). Với bảy bảng ở v4, [bản trước](../evidence/g9/7aa2d04/g9.5/base95.json) và [ứng viên](../evidence/g9/7aa2d04/g9.5/legacy95.json) đều trả 50001 cho 96 ca mới và 16 ca CTE |
| SCOPE-95, PRED-95, SCALAR-95, CTE-95 | [Ma trận](../evidence/g9/7aa2d04/g9.5/matrix95.json) có 420 lần đọc và 16 CTE. [Ca biên](../evidence/g9/7aa2d04/g9.5/guards95.json) gồm NULL, trùng, rỗng, 12 ca từ chối phạm vi, 8 ca từ chối CTE. Lỗi nhiều hàng trong biểu thức vô hướng đi từ 21000 tới 50002. Tràn COUNT kiểm bằng mô phỏng |
| META-95, LIMIT-95 | [112/112 lần bind RPC](../evidence/g9/7aa2d04/g9.5/rpc95.json) là `@n`, INTN dài 4 byte, token 0x26. Công cụ `catalog-lab` quan sát bind. Release kiểm độc lập giá trị, metadata và DONE. [Test Rust](../evidence/g9/7aa2d04/g9.5/features.json) kiểm cận AST và phản hồi |
| MAP-95, EXT-95 | [Sáu bảng](../evidence/g9/7aa2d04/g9.5/extend95.json) đạt 396 ca, lên bảy bảng đạt 420 và 16 CTE. Đã thử tên logic, tên trích dẫn, thiếu FK và SQLBatch. [Đổi tên vật lý](../evidence/g9/7aa2d04/g9.5/renamed95.json) giữ nguyên kết quả |
| PG-95, CACHE-95 | [Adapter](../evidence/g9/7aa2d04/g9.5/pg95.json) kiểm OID, quyền, ràng buộc, loại bảng kế thừa, thứ tự khóa, epoch và tái sử dụng statement. [RowDescription](../evidence/g9/7aa2d04/g9.5/describe95.json) giữ nguồn gốc cột cơ sở, tách biểu thức không có nguồn |
| LIVE-95, STREAM-95 | [Nạp lại](../evidence/g9/7aa2d04/g9.5/reload95.json) qua ba epoch, 16 từ chối và 8 sai lệch ở PG. [Bốn lần ngắt](../evidence/g9/7aa2d04/g9.5/overlap95.json). [Truyền hàng](../evidence/g9/7aa2d04/g9.5/stream95.json) đạt 18 lần đọc, 4.670 hàng, 5 lỗi dự kiến và hủy CTE đang chạy, kết thúc không còn phiên |
| BACK-95 | [Hai database](../evidence/g9/7aa2d04/g9.5/back95.json) rút phiên, readiness 503, từ chối kết nối mới và v5 trên bản cũ. Về G9.4 v4 đọc 30 + 294 ca, giữ bốn ảnh chụp trạng thái giống nhau ở từng database |
| LAB-95 | [53/53 bước](../evidence/g9/7aa2d04/regression/manifest.json), fmt, Clippy `-D warnings`, doctest, 286 Rust mặc định và 286 Rust với mọi feature, 70 Python. 12 test Rust cần môi trường chạy riêng theo [bảng fixture](../evidence/g9/7aa2d04/g9.5/features.json). [Hai image](../evidence/g9/7aa2d04/g9.5/images.json) source và offline × format 1–5 đều đạt, gồm cả 16 CTE trên v5 |

Hai profile tĩnh [ghi riêng](../evidence/g9/7aa2d04/g9.5/static.json) giữ kết quả theo mốc trước. Không cộng các lần thăm dò bị từ chối đúng thiết kế vào số ca ORM được hỗ trợ. Các client so giá trị, NULL, số hàng, thứ tự và metadata trong lúc chạy. Hồ sơ ứng dụng giữ thông tin lệnh, số hàng đã kiểm, metadata và token theo từng client. Muốn kiểm lại từng giá trị trên mạng cần chạy lại client.

**Các lần chạy lại.** Đợt tiền kiểm dữ liệu gặp lỗi thiếu dung lượng ở PG và đã chạy lại đạt 39/39 phép tham chiếu. Giải phóng ổ đĩa sau lỗi thiếu dung lượng khi Docker tạo lớp VFS cho image source, sau đó chạy lại bước lỗi và hoàn thành `seal`. Chạy lại BACK-94 khi Docker báo trùng cổng loopback. [Sổ lần thử](../evidence/g9/7aa2d04/g9.5/attempts.json) ghi lý do. Không bỏ ca, đổi ngưỡng hay đổi mã ứng viên để chạy qua.

## Các mốc đã khóa

[Bảng SHA](../evidence/g9/7aa2d04/g9.5/steps.json) đối chiếu [hồ sơ phát triển](../evidence/g9/7aa2d04/g9.5/development/) với từng tập con chạy lại trên ứng viên S6. S0 dùng binary `d7f0b54` và checkout đo `11bf230`. S3 và S4 trùng hash binary, tương tự S5 và S6. Vẫn lưu riêng mốc cho từng bước.

| Bước | Nguồn gateway | SHA-256 đầu | Ma trận | CTE | Lượt đo tính vào lịch |
|---|---|---|---:|---:|---:|
| S0 | `d7f0b54` | `278c6d7ccc3a` | 324 | 0 | 90 |
| S1 | `c71afb0` | `6d8a4d5c429b` | 372 | 0 | 92 |
| S2 | `f891d2d` | `4fedc44180f9` | 396 | 0 | 121 |
| S3 | `0f260f8` | `4be01326f602` | 396 | 16 | 149 |
| S4 | `b20ae0d` | `4be01326f602` | 420 | 16 | 178 |
| S5 | `6160019` | `33f469cddbcc` | 420 | 16 | 178 |
| S6 | `7aa2d04` | `33f469cddbcc` | 420 | 16 | 681 |

## BENCH-95

**Đã chạy đủ lịch. Chưa nghiệm thu hiệu năng.** [17 hồ sơ](../evidence/g9/7aa2d04/g9.5/benchmarks.json) có 1.489 lượt, gồm 808 trước S6 và 681 ở S6. Trong S6, 20 lượt `quick` dùng để chẩn đoán. [61 ô so cặp](comparisons.md) được tính riêng theo từng client, số phiên và quy mô. Không dùng một tỷ lệ trung bình để ký đạt.

| S6 | Lượt | Ô so cặp | Ổn định | Chưa kết luận | Cảnh báo |
|---|---:|---:|---:|---:|---:|
| Quick | 20 | — | — | — | — |
| Control | 27 | 3 | 3 | 0 | 0 |
| Regression | 158 | 14 | 6 | 8 | 0 |
| Full | 476 | 44 | 35 | 9 | 0 |
| **Tổng S6** | **681** | **61** | **44** | **17** | **0** |

17 hồ sơ chứa 11.641.624 mẫu thời gian lệnh, bao gồm cả hiệu chuẩn và tham chiếu PG. Tổng thời gian theo đồng hồ các profile là 6 giờ 01 phút 01 giây, có tính thời gian tạm dừng S5. Riêng `full` S6 chạy 2 giờ 44 phút 18 giây. Không tính lần `full` dở hoặc các phép chẩn đoán. Cả 17 ô chưa kết luận ở S6 đều do A/A nhiễu, mọi lượt A/B có đủ 100 lệnh trở lên.

- **Control**. Trên format 4 với một triệu đơn và 10 phiên Dapper, ba ô đều ổn định. Trung vị của ba tỷ số p95 B/A lần lượt là 1,001 cho R12, 0,924 cho R16 và 0,928 cho R17. Chỉ kết luận cho đúng ba ô này. Lần control S0 có một tỷ số hiệu chuẩn A/A 0,861 nên vẫn ghi nhiễu.
- **Regression**. Sáu ô 10 phiên ổn định. Cả bảy ô một phiên và R34 ở 10 phiên có A/A nhiễu. Ở [S4](../evidence/g9/7aa2d04/g9.5/bench/reg4/summary.json), Dapper R16v5 một phiên từng cảnh báo. Ba tỷ số p95 là 2,124 / 1,143 / 0,931, trung vị tăng 14,3%. S6 một phiên chưa đủ điều kiện để xác nhận hoặc bác bỏ dấu hiệu này.
- **Full**. Trên 100.000 đơn, 35 ô ổn định. Chín ô chưa kết luận gồm Dapper R12v5, R16v5 và R17v5 ở cả 1 và 10 phiên, Dapper R33 và R34 ở 1 phiên, Tedious R12v5 ở 1 phiên. Các ô LINQ trong lịch này đều ổn định.

### Cách tách lần chạy

- [S5](../evidence/g9/7aa2d04/g9.5/pause.json) chủ động ngắt sau lượt 35. Giữ đúng nhóm đầu 27 lượt, chạy lại từ lượt 28 để không ghép nửa cặp. Đã thử từ chối sai revision, đường chạy, dữ liệu và mẫu.
- Giữa đợt S6 môi trường bị ngắt. [Lần full dở](../evidence/g9/7aa2d04/g9.5/restart.json) dừng ở 360/476, có 19 nhóm đã khóa. Máy đổi định danh từ `3fb5b917` sang `03e80006`. Đã loại toàn bộ lần dở và đo mới cả 476 lượt trên máy sau, gồm A, B, A/A và PG. Các trường khác của manifest, fixture, tập CPU 0–4 và PG 17.12 giữ nguyên. 16 hồ sơ đã hoàn thành trước đó được kiểm lại riêng. Không coi cả chiến dịch là một lần chạy liên tục trên một máy.
- Binary Release và CLI build lại khớp SHA-256 trước khi chạy mới. CLI S0–S5 và S6 có hash tệp khác nhau, phần chương trình sau khi bỏ build ID trùng hash. DLL .NET có metadata bản build khác nhau, mã nguồn client giữ nguyên. Từng profile dùng chung client và runner cho hai phía. Đã kiểm lại 14 hồ sơ BENCH-94 bằng cả CLI trước và CLI mới.

### Chẩn đoán và bàn giao

[EXPLAIN thực ở 10.000 đơn](../evidence/g9/7aa2d04/g9.5/plans95.json) cho thấy R32 có 10.000 vòng SubPlan và R34 có 1.000. Thời gian thực thi generic / custom lần lượt là 12,732 / 12,715 ms và 1,434 / 1,199 ms. Đây là phép đo PG tách riêng, khác với p95 đầu cuối. [Lượt chẩn đoán R16, R17](../evidence/g9/7aa2d04/g9.5/diagnostics.json) ghi riêng thời gian compiler, PG, chờ hàng và TLS trên luồng cũ. Không lấy hiệu hai p95 để ước tính chi phí compiler.

[Chẩn đoán riêng trên format 5](../evidence/g9/7aa2d04/g9.5/diagnose5.json) dùng cùng tập 10.000 đơn và một phiên Tedious cho từng bản S0, S4, S6. Mỗi bản trả đúng 501 hàng R16 và 900 hàng R17 qua hai lần gọi mỗi mã, từ prepare tới cache hit. Trên S6, lần gọi lại R16 mất 166 µs cho biên dịch, 4.930 µs ở PG, 4.058 µs chờ hàng và 75 µs ghi TLS. Các khoảng PG và chờ hàng chồng nhau. Mẫu này không đủ xác định nguyên nhân cảnh báo p95 của Dapper ở S4.

D giữ lịch và mốc A/B, chạy lại đúng profile trên máy rảnh và lưu riêng lần đo mới. Với các hàng chưa kết luận trong [bảng so sánh](comparisons.md), D kiểm A/A và số mẫu trước. Nếu xuất hiện cảnh báo, B đối chiếu SQL và slot, C đo kế hoạch PG cùng kiểu bind, A ghi thời gian tới hàng đầu và DONE. Không thay kết luận cũ bằng kết quả chọn lọc. Xem [bàn giao từng luồng](../status.md#bàn-giao-g95).

### Kiểm lại từ bản sạch

[Trình kiểm](verify.py) xác minh hash tệp, SHA nguồn, phiên bản, 53 bước và các ma trận. CLI Rust đọc lại lịch, mẫu, phân vị và kết luận, so dấu vân tay kết quả với [kỳ vọng độc lập](check_scales.py). Đã thử từ chối thiếu ca, trùng ID, đảo thứ tự, mất nguồn, đổi NULL, đổi lockfile, tráo image, sai baseline và fixture, thiếu mẫu thời gian ngay cả khi tính lại checksum. Xem [hướng dẫn](runbook.md#kiểm-ngoại-tuyến) để lặp lại.
