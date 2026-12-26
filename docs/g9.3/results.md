# G9.3 · Đọc dữ liệu có kiểu bằng Rust

**26-12-2026 · 42/42 tổ hợp, 180/180 biến thể trên PostgreSQL 17.12 trong lab.** EF Core LINQ, Dapper và Tedious cùng đọc đúng 14 nghiệp vụ. Trong đó, 8 nghiệp vụ mới trên Products bao phủ 96 biến thể. R01–R06 giữ kết quả của [G9.2](../g9.2/results.md). Đây là độ phủ của [bộ ca cố định](acceptance.md), chưa đo độ phủ ứng dụng thật hay mức tương thích chung với SQL Server.

[Phạm vi](../g9.3.md#giới-hạn-kế-hoạch-và-review) · [Kiến trúc](../decisions/0009-g93.md) · [Chạy lại](runbook.md) · [Bàn giao A–D và review](../status.md#bàn-giao-g93) · [Manifest](../evidence/g9/b439cd3/g9.3/manifest.json) · [Từng ca](../evidence/g9/b439cd3/g9.3/cases.json)

## Phạm vi được chứng minh

Ứng dụng dùng SQL Server driver kết nối TDS qua TLS. PoSQL giải mã tham số, phân giải tên và biểu thức theo catalog, sinh SQL có bind, kiểm schema và quyền trong giao dịch đọc rồi trả metadata và hàng cho ứng dụng. Sáu crate dịch vụ dùng Rust 1.95.0. C#, Node.js và Python chỉ tham gia thử nghiệm bên ngoài.

- Dùng `catalog-v1` với [TOML format 3](../../crates/posql-catalog/src/lab-v3.toml) cho ba bảng. Mặc định vẫn là `customers-v1`. Chọn format khi khởi động. SIGHUP chỉ áp dụng trong cùng format, phải bật rõ ràng.
- EF Core SQL Server 10.0.6 và Dapper 2.1.66 dùng Microsoft.Data.SqlClient 6.1.8. Tedious 18.6.1 là driver TDS độc lập. Tổng cộng có ba client và hai driver. [Lệnh EF thực thi](../evidence/g9/b439cd3/g9.3/matrix.json) được ghi bằng interceptor trong lab. Đối chiếu đối tượng và metadata, gồm cả khi không có hàng.
- Giới hạn ở SELECT, một lệnh mỗi lần. Phép chiếu và điều kiện mới áp dụng cho một bảng. R06 vẫn chỉ mở INNER hoặc LEFT JOIN qua quan hệ đã khai báo. Chưa có ghi, giao dịch do client điều khiển, thủ tục, migration, JOIN tổng quát hoặc đối chiếu SQL Server. [Các kiểu và toán tử còn mở](../decisions/0009-g93.md#giới-hạn-còn-lại) cần quyết định riêng.
- PERF-08 và 207 đường tiếp tục hoãn. Staging mở **0/11**. Chế độ buộc TLS của lab chạy trên dữ liệu tổng hợp trong môi trường cô lập. Không đưa ứng dụng thật vào thử.

## Kết quả theo từng bước

Bản ghép `b439cd317a5bc35feec65fae0b802e215885a976` xuất phát từ [kế hoạch `ef93624`](https://github.com/OrgGem/posql/commit/ef93624169b96b6d6eb88852cd3f826038a6595f). Các bước S0–S5 cùng chạy trên bản ghép này. Mỗi bước dựng lại PostgreSQL và mở dần cột bằng cấu hình. Không cộng các bước tăng dần, lượt kiểm chéo, múi giờ, image hoặc ca lỗi vào mẫu số cuối.

| Bước | Phần đưa vào kiểm | Tổ hợp | Biến thể |
|---|---|---:|---:|
| [S0](../evidence/g9/b439cd3/g9.3/step0.json) | R01–R06, Customers và Regions | 18/18 | 84/84 |
| [S1](../evidence/g9/b439cd3/g9.3/step1.json) | R07, R11, R12, SKU bigint, bit, số nguyên, IN, BETWEEN, CAST, CASE, COALESCE | 27/27 | 120/120 |
| [S2](../evidence/g9/b439cd3/g9.3/step2.json) | R08, giá decimal(12,2) và cờ trạng thái | 30/30 | 132/132 |
| [S3](../evidence/g9/b439cd3/g9.3/step3.json) | R09, ngày và datetime2(3) | 33/33 | 144/144 |
| [S4](../evidence/g9/b439cd3/g9.3/step4.json) | R10, GUID và nhị phân, NULL và rỗng | 36/36 | 156/156 |
| [S5](../evidence/g9/b439cd3/g9.3/step5.json) | R13, R14, Unicode, real và float(53) | 42/42 | 180/180 |
| [S6](../evidence/g9/b439cd3/g9.3/matrix.json) | TOML đầy đủ, ba client, quyền, rỗng, NULL và kiểm thêm UTC+7 | 42/42 | 180/180 |

| Client | R01–R06 | R07–R14 | Hàng đã đối chiếu | Tập rỗng có metadata |
|---|---:|---:|---:|---:|
| EF Core LINQ | 28/28 | 32/32 | 86 | 13 |
| Dapper | 28/28 | 32/32 | 86 | 13 |
| Tedious | 28/28 | 32/32 | 86 | 13 |

[Đổi ánh xạ vật lý](../evidence/g9/b439cd3/g9.3/alternate.json) sang bảng `"Product.Items"` và cột `"Mixed SKU"` rồi khởi động lại cùng binary cho kết quả trùng cả 180 ca. Không có nhánh xử lý riêng cho tên vật lý này. Mỗi ứng dụng so dữ liệu với fixture, báo số hàng đã kiểm và trạng thái metadata. Với R07–R14, Tedious còn quan sát DONEINPROC và DONEPROC. Đường .NET kiểm qua API của driver. Số phiên sau dọn được đo theo nhóm.

## Hành vi và bằng chứng ngoài ma trận

| Mã | Kết quả kiểm riêng |
|---|---|
| BASE-93 | [G9.2](../evidence/g9/b439cd3/g9.3/baseline92.json) đọc đúng 84 ca cũ, từ chối 96 ca mới với 50001. Đối chiếu mã khai báo RPC của G9.2 cho thấy bảy nhóm có kiểu ngoài int và nvarchar. R13 dùng nvarchar(80) nhưng Products chưa đăng ký. Chỉ mã lỗi không cho biết tầng từ chối. [SQLBatch trên Customers](../evidence/g9/b439cd3/g9.3/cross.json) tách 11 phép mới khỏi lỗi thiếu bảng và bộ giải mã RPC. Hai binary đều giữ từ chối trên format 2, bản mới nhận cả 11 trên format 3 |
| MAP-93 | [Kiểm khởi động](../evidence/g9/b439cd3/g9.3/cross.json) từ chối 9 cấu hình sai và 4 trường hợp schema sai trước công bố. Khi schema đang phục vụ sai, readiness chuyển 503 và trở lại 200 sau phục hồi. [Kiểm nạp lại](../evidence/g9/b439cd3/g9.3/reload93.json) từ chối 13 ứng viên, trong đó có đổi kiểu, scale và độ dài |
| RPC-93 | [Đầu quan sát](observe.py) ghi trên binary Rust riêng bật `catalog-lab`. [96 RPC, 192 tham số](../evidence/g9/b439cd3/g9.3/types.json) đúng thứ tự và độ rộng. Với giá decimal(12,2), SqlClient gửi NUMERICN 17 byte và Tedious gửi DECIMALN 9 byte. [Kiểm Release](../evidence/g9/b439cd3/g9.3/guards.json) xác nhận 13 cột trên 6 hàng và tập rỗng, 13 bind NULL, 11 ca từ chối rồi đọc được. Lượt UTC có 19 lệnh tới executor |
| NUM-93 | [Codec Rust](../../crates/posql-tds/src/rpc/tests/v3.rs) và [PG](../evidence/g9/b439cd3/g9.3/pg93.json) kiểm precision đến 38, làm tròn ±1,235 thành ±1,24, từ chối tràn khi đổi 9,995 sang decimal(3,2). [Biên bổ sung](../evidence/g9/b439cd3/g9.3/edges.json) kiểm cộng trừ vượt cận int và bigint. Tám giá trị ngoài độ rộng số nguyên bị chặn ngay tại driver. Không tính chúng là ca đến gateway. Tedious trả decimal qua Number, không chứng minh 38 chữ số ở JavaScript |
| TIME-93 | [Kiểm ở hai múi giờ](../evidence/g9/b439cd3/g9.3/edges.json) gồm ngày hai bên tháng 2 năm 1900 và ngày nhuận năm 2000. [R09 và SQLBatch](../evidence/g9/b439cd3/g9.3/matrix.json) kiểm năm 1 và 9999. Ba client kiểm datetime2(3), Rust và PG kiểm scale 0–6. Chưa hỗ trợ scale 7 hoặc offset |
| BYTES-93 | [Ca bổ sung](../evidence/g9/b439cd3/g9.3/edges.json) xác nhận GUID nhiều dạng và zero, Tag NULL dùng đủ 16 byte fallback. Dữ liệu 17 byte bị từ chối với 50001 và phiên vẫn dùng được. Các ca Unicode gồm ký tự tổ hợp, emoji và tham số rộng 50, 80, 4.000 đơn vị UTF-16. So bằng có phân biệt hoa thường và dấu, chỉ bỏ U+0020 cuối hai vế |
| EXPR-93 | [SQLBatch](../evidence/g9/b439cd3/g9.3/cross.json) kiểm đủ 9 cặp TRUE, FALSE, UNKNOWN, thay ngoặc, NULL và tràn hai phía. [Compiler và PG](../evidence/g9/b439cd3/g9.3/expressions.json) kiểm CAST, tràn và nhánh không chọn. R11 dùng ba bind cho IN. OPENJSON vẫn bị từ chối |
| LIMIT-93 | [Bảy cặp biên](../evidence/g9/b439cd3/g9.3/cross.json) nhận đúng 256 token, 8.192 byte, 16 mục IN, 32 bind, 32 cột, sâu 16, 128 nút. Vượt một đơn vị trả 50001. Lệnh sau vẫn thành công. [Kiểm RPC ở Rust](../../crates/posql-tds/src/rpc/tests/v3.rs) tách khỏi SQLBatch |
| PG-93 và CACHE-93 | [Adapter Rust trên PG 17.12 TLS](../evidence/g9/b439cd3/g9.3/pg93.json) giữ 0 phiên sau dọn. Kiểm 10 lần sai rồi khôi phục CHECK, typmod, cờ NULL và quyền. Từ chối LATIN1 và nguồn tính toán sai. Dùng lại statement với NULL cùng kiểu, tách khi thay n, p, s, kiểu logic chung INT2, OID, nguồn tính toán hoặc epoch. Epoch dùng hai phiên với snapshot riêng |
| LIVE-93 | [Format 2](../evidence/g9/b439cd3/g9.3/overlap92.json) và [format 3](../evidence/g9/b439cd3/g9.3/overlap93.json) đều thử thêm và đổi tên cột khi có giao dịch đọc. Hai thế hệ cùng kiểm đủ 1.000 hàng theo metadata riêng. ATTENTION và ngắt trong lúc SIGHUP hoặc SIGTERM hủy PG, không có DONE thành công. Thử đúng hạn rút phiên dùng đồng hồ Rust mô phỏng |
| STREAM-93 | [TDS qua TLS](../evidence/g9/b439cd3/g9.3/stream93.json) kiểm sát và đúng 1 MiB, thêm một byte, 1.000 và 1.001 hàng, NOCOUNT hai trạng thái, đọc chậm, lỗi sớm và muộn. Ba lỗi 50002 đều đóng phiên, năm lệnh JOIN độc lập thành công. [PG-93](../evidence/g9/b439cd3/g9.3/pg93.json) kiểm riêng độ rộng 32 cột |
| BACK-93 | [Hai chuỗi quay lui](../evidence/g9/b439cd3/g9.3/back.json) trên cùng cụm PG tạm, mỗi chuỗi một database đã chuẩn bị trước. G9.3 đọc Products, nhận SIGTERM trong lúc một lệnh chờ khóa, readiness 503, từ chối kết nối mới, trả hết hàng rồi thoát 0. Không còn phiên PG. G9.2 từ chối format 3, lên lại bằng format 2 với readiness 200 và 30 + 54 ca đúng. Ba lần lấy băm mỗi database cho kết quả giống nhau |

## Lỗi phát hiện và cách xử lý

1. **Dapper R09.** `Updated<@before` từng trả 50001 do parser đọc `<@` thành toán tử riêng. B sửa `1ddf528`, giới hạn nhận dạng ở vị trí hợp lệ trong format 3. Lệnh gốc và lệnh EF cho cùng kết quả.
2. **Tedious ở UTC+7.** Khi dùng `useUTC: true` tại Asia/Ho_Chi_Minh, driver chặn R09.04 trước khi gửi RPC vì kiểm mốc cuối năm 9999 theo giờ địa phương. D dùng ISO có Z với UTC và ISO không Z cùng `useUTC: false` khi kiểm giờ dân sự UTC+7. Giữ nguyên mọi ca, so lại cả dữ liệu trả về. Chưa kiểm các múi giờ chuyển giờ mùa hè.
3. **Nhánh CASE bỏ qua vẫn gây tràn.** PG thay tham số bằng hằng trong lúc lập kế hoạch. Lượt `37b529b` đã dừng, không dùng số liệu của lượt cũ. C sửa `bb9747b`, D thêm kiểm `6b21f3a`. Chỉ khi format 3 đọc một bảng có bind, dùng `SET LOCAL plan_cache_mode = force_generic_plan` trong giao dịch. CASE, ISNULL, COALESCE không còn lỗi ở nhánh bỏ qua. Nhánh được chọn vẫn báo tràn. Cần đo hiệu năng riêng với dữ liệu có độ chọn lọc thay đổi.
4. **Công cụ lab.** Lần đầu kiểm BACK-93 dừng trước lúc khởi động do kết quả JSON từ PG xuống dòng. Bộ quan sát chuyển sang `jsonb_agg`. Lượt đầu của 23 lệnh ứng dụng ghi đủ báo cáo và `PASS all clients`, shell cha trả 1. [Lượt kiểm lại](../evidence/g9/b439cd3/g9.3/confirmation.json) dùng thư mục trống. Đã xác nhận 23/23 lệnh thành công, mã thoát cuối 0. Nội dung từng JSON khớp sau khi bỏ hai trường thời gian bắt đầu và kết thúc. [Lịch sử](../evidence/g9/b439cd3/g9.3/attempts.json) giữ rõ sự cố và phạm vi chạy lại.
5. **Dung lượng Docker.** Lần đầu build từ nguồn dừng với mã 102 vì hết chỗ trên ổ chứa các lớp VFS. Việc này cũng chặn tạo PG tạm cho lần kiểm lại `overlap92`. Sau khi dọn các tệp build tạm của lab và ba lớp cache trung gian PoSQL cũ, chạy tiếp từ `source-build` với `--resume` và từ `overlap92` trên chính SHA đã khóa. Lịch sử giữ lần thử đầu cùng mã băm log. Không sửa mã hoặc đổi image đối chứng.

## Hồi quy và image

- [Hồi quy ứng dụng](../evidence/g9/b439cd3/g9.3/matrix91.json) giữ 30/30 ở format 1 và [84/84 ở format 2](../evidence/g9/b439cd3/g9.3/matrix92.json). Năm truy vấn LINQ ban đầu vẫn đạt lần lượt 0/5 ở mỗi [hồ sơ tĩnh](../evidence/g9/b439cd3/g9.3/static.json), [3/5 ở format 1](../evidence/g9/b439cd3/g9.3/comparison1.json), [5/5 ở format 2](../evidence/g9/b439cd3/g9.3/comparison2.json) và [5/5 ở format 3](../evidence/g9/b439cd3/g9.3/comparison3.json). Lệnh raw `SELECT 1 AS [Value]` thiếu FROM vẫn trả 50001 ở cả ba format catalog.
- [LAB-93](../evidence/g9/b439cd3/regression/functional/coverage.json) · **53/53 bước**, gồm fmt, Clippy, 209 test Rust, doctest, 70 test Python, PG, TLS, các bộ cũ và đóng gói. [Kiểm mọi feature](../evidence/g9/b439cd3/g9.3/features.json) chạy lại 209 test, không cộng hai lần. 8 test Rust cần điều kiện riêng được gọi theo lịch 53 bước. Hai ca bổ sung dưới feature `catalog-lab` chạy qua [PG-92](../evidence/g9/b439cd3/g9.3/pg92.json) và [PG-93](../evidence/g9/b439cd3/g9.3/pg93.json).
- [Hai image](../evidence/g9/b439cd3/g9.3/images.json) dùng đúng ID ghi tại [seal](../evidence/g9/b439cd3/regression/manifest.json). Mỗi image chạy format 1, kiểm thay bảng và OID, chạy đủ 84 ca format 2 và 180 ca format 3, kiểm dọn và dừng. ID rút gọn là `9e361b21e2d5` cho bản build từ nguồn và `fd07362fd21e` cho bản offline. Đối chiếu ID đầy đủ trong manifest.

## Cách đọc hồ sơ

Chạy `python3 docs/g9.3/verify.py` từ bản bàn giao. [Manifest](../evidence/g9/b439cd3/g9.3/manifest.json) xuất phát từ SHA sạch, ghi SHA từng luồng, phiên bản, băm mã nguồn, lockfile, catalog, fixture, client và báo cáo. SHA-256 Release là `eb4b174dbfe62a6eb6209b1b30a80f6949da2ab940db13aac6cf282e2c9f3d34`. Binary lab quan sát tham số và hai binary đối chứng có băm riêng. Digest ngữ nghĩa TOML khác với SHA-256 của tệp.

Các lệnh chạy từ checkout `b439cd3`. Trong báo cáo đối chứng, `revision` chỉ nguồn runner, `sha256.gateway` chỉ binary thực sự được chạy. PG-92 và PG-93 gọi test adapter Rust với fixture riêng, liên kết bằng băm và lệnh chạy. Bộ quan sát sau khi khóa mã nằm ở `docs/g9.3`, có băm riêng. Các báo cáo chỉ có lệnh và dữ liệu tổng hợp. Việc xác minh ngoại tuyến kiểm tính nhất quán của hồ sơ. Để tái hiện trên PG thật, theo [hướng dẫn](runbook.md#kiểm-tra-từ-checkout-sạch).
