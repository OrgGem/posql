# G9.3 · Điều kiện nghiệm thu đường đọc có kiểu

**Giới hạn review** — [Phạm vi](../g9.3.md#giới-hạn-kế-hoạch-và-review) · [ADR 0009](../decisions/0009-g93.md) · [Mẫu lệnh ngoại tuyến](linq.md). Xem [kết quả đã chạy](results.md) và [hướng dẫn kiểm độc lập](runbook.md) trên `b439cd3`. Giữ mẫu số và dữ liệu đã chốt ở `ef93624`.

## Dữ liệu và cách tính

| Nhóm | Tệp chuẩn | Mỗi client | Ba client |
|---|---|---:|---:|
| R01–R03 | [G9.1](../../tests/clients/orm/cases.json) với 3 khách hàng | 10 | 30 |
| R04–R06 | [G9.2](../g9.2/cases.json) với 9 khách và 2 vùng | 18 | 54 |
| R07–R14 | [Products](cases.json) với 6 sản phẩm, 13 cột và 4 biến thể mỗi nghiệp vụ | 32 | 96 |
| **Tổng trên format 3** | **14 nghiệp vụ** | **60** | **180** |

- Băm SHA-256 tệp mới là `d4e34a6deca955e2bcf8a5716c8c8e898c440e2d8636cedfece8edd032688630`. Hai băm cũ nằm ở `existing`. Chỉ lấy danh sách `cases` trực tiếp trong từng tệp, không cộng lại các ca tham chiếu. D khóa lại trên SHA kế hoạch đã chốt nếu thay fixture có chủ đích.
- D dựng dữ liệu tổng hợp bằng quyền quản trị tách biệt. Chỉ gateway dùng role đọc. Các lượt R01–R03 và R04–R06 có đúng số khách tương ứng. Tất cả nhóm dùng cùng binary và TOML cuối, tách dữ liệu bằng fixture. Kiểm PG thật trước mỗi nhóm, không dùng kết quả do gateway sinh làm đáp án.
- `queries.params` chỉ tên không kèm `@`, khớp vị trí trong `args`. `queries.columns` xác định thứ tự cột trong `rows`. Mỗi tập kết quả theo Id tăng dần. Bigint và decimal biểu diễn bằng chuỗi cơ số 10 chính xác, giữ hai chữ số sau dấu thập phân cho Price. GUID dạng chuẩn chữ thường, byte dạng hex không tiền tố, chuỗi rỗng khác NULL. Ngày ISO, timestamp không offset và có ba chữ số phần giây. Không chuẩn hóa Unicode khi so kết quả.
- Dùng EF Core SQL Server 10.0.6, Dapper 2.1.66 qua Microsoft.Data.SqlClient 6.1.8 và Tedious 18.6.1, PG 17.12 cùng Rust 1.95.0 làm phiên bản bắt đầu. Dùng ba ứng dụng hoặc tiến trình độc lập, hai driver TDS. Khóa phiên bản SDK, runtime, lockfile và hình ảnh. Thay phiên bản phải chạy đối chiếu lại.
- Một tổ hợp là một mã R trên một client, đạt khi **mọi** biến thể, khởi tạo, giải mã, kiểm metadata, kết quả cuối và dọn đều đạt. Mục tiêu 14 × 3 = **42 tổ hợp**, (10 + 18 + 32) × 3 = **180 biến thể**. Ghi đạt, trượt, bị chặn hoặc chưa thử. Không bỏ ca sau lỗi đăng nhập. Không cộng lần chạy lại, ca âm, ca wire riêng, format cũ hoặc image vào mẫu số.
- D đã kiểm ngoại tuyến tám hình dạng `DbCommand`, đối chiếu 32 ca trên dữ liệu trong bộ nhớ với số nguyên, giá theo đơn vị 0,01 và phép bỏ U+0020 cuối hai vế khi lọc Label. Các phép lọc trả tổng 45 hàng và 8 tập rỗng. Đây là kiểm tra tính nhất quán của fixture. Khi triển khai phải kiểm từng hàng và cột, không chỉ đếm hàng.

## Bằng chứng từ ứng dụng

1. D dùng LINQ và thực thi `ToListAsync()`. Interceptor ghi lệnh lab thực thi, tên tham số, SqlDbType, Size, Precision, Scale, khả năng NULL và thứ tự. Không lưu giá trị thật. Thấy đủ các phép chiếu ở server trong command, một tập kết quả, một lần thực thi. Kiểm DTO hoặc scalar thật. Không cho phép tính cột tại client hoặc lấy SQL viết tay làm bằng chứng LINQ.
2. Dapper cần khai báo tường minh cỡ và kiểu. R09 dùng DateTime với `DbType.Date` hoặc `SqlDbType.Date`, không dựa vào suy luận DateOnly. Chọn DateTime2 scale 3. R10 đặt cỡ fallback 16 byte cả khi rỗng. Nếu cần bộ chuyển đổi riêng, kiểm lại SqlParameter thực tế. Tedious chỉ định precision, scale, length cả khi NULL, đọc bigint không qua Number. Ở UTC dùng `useUTC: true` và ngày ISO có Z. Ở Asia/Ho_Chi_Minh dùng `useUTC: false`, ISO không Z và kiểm thành phần giờ địa phương. Xem [lý do và phạm vi](runbook.md#mẫu-ứng-dụng). Tránh `Date.UTC(1, ...)` tự đổi năm 0001 thành 1901. Đọc lệnh R11 với ba tham số riêng. R10 và R12 có bind ở SELECT trước WHERE.
3. So metadata trước hàng đầu kể cả tập rỗng. Kiểm tên, thứ tự, kiểu, bề rộng, precision, scale và nullable từ `GetSchemaTable()` và sự kiện `columnMetadata`, kết hợp vector byte độc lập. Kiểm token DONE, DONEINPROC, DONEPROC, NOCOUNT và lỗi qua kênh hỗ trợ quan sát. Chặn việc đếm thành công khi chỉ đọc được phần đầu của luồng.
4. Kiểm riêng độ chính xác. Tedious trả decimal qua Number, dùng giá trị đại diện đã biết chính xác ở đơn vị nhỏ nhất và đối chiếu thêm byte đầu vào, đầu ra. Dùng bigint ngoài ±(2^53−1), cả min và max int64. Kiểm đúng 32 bit của REAL và 64 bit của FLOAT(53) trước khi so hiển thị. Dữ liệu độ chính xác ngoài khả năng của driver phải ghi rõ đường chứng minh khác.

## Các nhóm bắt buộc ngoài 180 ca

| Mã và chủ trì | Ca phải chạy | Điều kiện đạt |
|---|---|---|
| BASE-93 · D | Kiểm bằng chứng tại checkout G9.2 `e20e141`. Chạy format 2 trên binary G9.2. Chụp lệnh và phân loại từng ca mới trên nền cũ. Kiểm cú pháp mới riêng trên bảng cũ nếu Products chưa đăng ký | G9.2 giữ 84/84. Ghi rõ điểm từ chối đầu tiên. Lỗi thiếu bảng không chứng minh parser từ chối phép mới |
| MAP-93 · B/C | Tệp có format lạ, trùng ID, đổi tên và đích, độ dài hoặc p,s ngoài miền, đổi kiểu khi reload, thiếu CHECK hay CHECK sai cột, nới điều kiện, FK mất hiệu lực | Không mở cổng khi startup sai. Từ chối ứng viên, giữ snapshot hợp lệ. Nếu schema hiện hành sai, /ready 503, khôi phục về 200 sau sửa |
| RPC-93 · A | SQLBatch chiếu tường minh cả 13 cột cho 6 hàng và tập rỗng. RPC từng kiểu có giá trị và NULL, thay thứ tự, lặp tên hợp lệ trong SQL. Thử `decimal(12, 2)` cạnh hai tham số khác. Thử khai báo, độ dài, bit, UTF-16, scale, dấu decimal, số đặc biệt và PLP sai | Đọc đúng từng loại token và byte. NULL không mất kiểu hoặc lẫn chuỗi rỗng. Sai thông điệp đủ khung trả 50001 trước PG và còn đọc được. Khung cắt đóng an toàn |
| NUM-93 · A/C | 0, 255, −1, 256 của tinyint. Hai biên mỗi số có dấu, ±1 qua biên. Decimal p=1,9,10,19,20,28,29,38 tại s=0 và s=p. CAST 1,235 và −1,235 xuống scale 2, 9,995 sang decimal(3,2). REAL/FLOAT gồm ±0, số nhỏ nhất, cực hữu hạn, NaN và vô cực | Chỉ nhận giá trị hợp lệ. CAST cho 1,24 và −1,24, trường hợp sau làm tròn tràn phải lỗi. Xác minh 38 chữ số bằng codec Rust, PG và giải mã byte độc lập. Kiểm số âm trên hàng 6 vì R08 không chiếu hàng này |
| TIME-93 · A/C | Năm 1, 9999, 1900 không nhuận, 2000 nhuận, 23:59:59.999, trước và sau epoch PG, datetime2 s=0..6 và s=7. Chạy lại ở UTC và Asia/Ho_Chi_Minh | Giữ ngày và giờ dân sự. Không mất chữ số ở đường Rust và PG, không nhận tick dư hoặc scale 7. Phân biệt ở đúng cận R09.03 và R09.04 |
| BYTES-93 · A/C | GUID mẫu bất đối xứng, chữ hoa thường, GUID zero và NULL. BYTEA NULL, rỗng, `00`, đầu 0, cỡ n−1, n, n+1 và 8.000. R10 với Tag NULL và fallback 16 byte. Đổi Label giữa 50 và 80, thử 4.000 đơn vị, emoji và ký tự tổ hợp | So byte từng vị trí và cờ NULL. Không trộn cỡ hoặc cắt ngầm. Dữ liệu vượt miền bị chặn khi kiểm schema hoặc lỗi dữ liệu. Phân biệt số ký tự PG, số đơn vị UTF-16 và byte TDS |
| EXPR-93 · B | Bảng chân trị TRUE/FALSE/UNKNOWN, hai cách đặt ngoặc AND/OR, NOT IN chứa NULL, BETWEEN ở cả hai cận, NULL có kiểu trong CASE, COALESCE và ISNULL. CAST số nguyên, cộng trừ tràn, so miền khác nhau | Đúng kết quả và kiểu, slot, nhãn, nullable. Với `Id NOT IN (1, NULL)` không trả hàng. Ép hẹp nguy hiểm, chia, toán tử hoặc hàm chưa duyệt bị từ chối. Không phát SQL thô từ AST |
| LIMIT-93 · B/A | IN có 16/17 mục, bind lặp cùng tên, biên và vượt giới hạn bind, token, độ sâu, số nút, cột và khung. Thử cột ẩn trong CASE hoặc WHERE, OPENJSON, JOIN chưa duyệt | Các ca dương hợp lệ được nhận, ca âm bị chặn đúng tầng. Chứng minh 50001 không đến PG và giữ được lệnh kế trên cùng kết nối |
| PG-93 · C | Gỡ quyền, cấp quyền ghi gián tiếp, thay OID, sai typmod, đổi scale, nullable, cột ẩn, nguồn tính toán giả, thay tên vật lý có dấu chấm. Đổi cột mà biểu thức chỉ phụ thuộc gián tiếp | Kiểm cả khi không có hàng. Nguồn sai hoặc mất quyền báo 50002, không báo thành công. Phục hồi đọc đúng sau khôi phục. Tên mới chỉ cần cấu hình |
| CACHE-93 · C | Dùng một phiên, lặp tham số khác giá trị và NULL cùng kiểu. Thay n, p, s, tinyint ↔ smallint, OID, chữ ký biểu thức hoặc epoch | Đúng dữ liệu và sự kiện dùng lại hoặc prepare. Không dùng lại sai kiểu dù PG cùng INT2 hoặc TEXT. Không lẫn cache giữa phiên |
| LIVE-93 · A/C/D | [Lịch G9.2](../g9.2/acceptance.md#lịch-tái-hiện-reload-92) trên format 2 và 3. Giữ giao dịch đang đọc, phiên rỗi và phiên dở đăng nhập. Thử thay kiểu và đổi format cả hai chiều. Hủy khi chờ khóa, khi đang trả hàng và lúc SIGTERM | Chỉ đổi epoch sau COMMIT. Tệp trùng giữ phiên. Không trộn metadata. ATTENTION và ngắt không thành công giả, sau dọn không còn giao dịch, phiên PG hay khóa. Đo riêng lần hết hạn mô phỏng và lần thử qua TLS |
| STREAM-93 · A/C | Đúng 1.000 và 1.001 hàng, sát và vượt 1 MiB, 32 cột rộng, lỗi trước hàng đầu và sau hàng đầu, client đọc chậm, NOCOUNT bật và tắt | Không phát quá giới hạn, không cắt để báo thành công. Kiểm lỗi muộn, đóng TDS, rollback hoặc loại kết nối PG, các phiên độc lập vẫn đọc được |
| BACK-93 · D | Tắt nhận mới, dọn phiên, thử binary G9.2 với format 3 rồi khởi động lại bằng format 2 đã kiểm. Không dùng thay đổi nóng để hạ phiên bản | Binary cũ từ chối tệp mới. Cặp cũ hợp lệ trả /ready 200 và 84/84, không cần sửa dữ liệu hay xóa Products |
| LAB-93 · D | Kiểm toàn bộ bản ghép, hai cách đóng gói và bằng chứng theo phần dưới | Không bỏ qua ca trượt, không trộn SHA binary và runner, có thể kiểm lại độc lập |

## Các vector để kiểm tra độc lập

Khảo sát ngoại tuyến trên Tedious 18.6.1 với `useUTC: true`. Hai cột hex lấy từ `generateTypeInfo` và `generateParameterData` của **tham số**, không gồm trường độ dài giá trị riêng. Đây là điểm so sánh cho A, không thay thế kiểm đầu ra COLMETADATA và ROW. Triển khai cần thêm vector NULL, sai độ dài, số âm, kiểu cố định và dạng nullable, cùng bộ giải mã độc lập.

| Tham số | TYPE_INFO | Payload |
|---|---|---|
| bigint nhỏ nhất | `2608` | `0000000000000080` |
| decimal(12,2) giá 9999999999,99 | `6a090c02` | `01ff0fa5d4e8000000` |
| date ngày 0001-01-01 | `28` | `000000` |
| datetime2(3) cuối ngày 9999-12-31 | `2a03` | `ff5b2605dab937` |
| GUID của sản phẩm 1 | `2410` | `33221100554477668899aabbccddeeff` |
| varbinary(16) hai byte DE AD | `a51000` | `dead` |

## Hồi quy, tái hiện và quyết định qua mốc

1. **Lịch sử.** Chạy `python3 docs/g9.2/verify.py` từ checkout sạch `e20e141`, vì hồ sơ này xác minh cả Cargo.lock và mã băm công cụ tại thời điểm chốt. Không sửa manifest cũ để khớp dependency mới. Đối chứng binary và TOML theo [runbook G9.2](../g9.2/runbook.md).
2. **Rust.** Cố định SHA ứng viên, kiểm không có tệp bẩn. Chạy `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace --all-targets`, doctest và test Python theo [lịch 53 bước](../../tests/g81_checks.py). Duy trì nhóm Rust chạy riêng có fixture PG sau feature `catalog-lab`. Không làm thay đổi tùy tiện danh sách tám ca ignored mà [bộ xác minh](../../tests/g81_verify.py) kiểm. Bổ sung Clippy cho feature và gọi test PG mới đích danh.
3. **Ứng dụng.** Chạy lại hai hồ sơ tĩnh, G9.1 format 1 đạt 30/30, G9.2 format 2 đạt 84/84, so kết quả năm lệnh LINQ cũ lần lượt 0/5 trên mỗi hồ sơ tĩnh, 3/5, 5/5 và 5/5 trên format 3. Kiểm `raw-value` riêng. Lặp R01–R14 trên format 3 gồm cả [quay lui và nạp lại](../g9.2/runbook.md#nạp-lại-và-rút-phiên).
4. **Image.** Yêu cầu `seal` thành công trên 53 bước và hai image source, offline. Đối chiếu ID, chạy lại format 1, 2 và 3 trên mỗi image với thư mục chỉ đọc. Cấm dùng tag thay ID khi tổng hợp. Không chạy `screen`, PERF-08, staging hoặc đối chứng SQL Server.
5. **Hồ sơ.** D lưu `docs/evidence/g9/<sha>/g9.3/` với `manifest.json`, `matrix.json`, `types.json`, `expressions.json`, `guards.json`, `reload.json`, `images.json` và đường dẫn tới `regression/`. Lưu SHA nguồn gateway và runner, thời điểm UTC, băm binary, lockfile, TOML, digest, fixture, phiên bản driver và lệnh. Mỗi dòng giữ mã ca, client, giai đoạn, kết quả dự kiến và quan sát, schema, số hàng, tình trạng token, lỗi và phạm vi đo dọn phiên. Phân biệt giả lập với TLS và PG thật. Chỉ dùng dữ liệu tổng hợp.
6. **Xác minh.** Kiểm lại báo cáo từ một clone sạch. Thay code, cấu hình hay dependency của gateway sau khi khóa thì tạo ứng viên mới. Nếu chỉ thay bộ quan sát, lưu hai SHA và chạy lại mọi kiểm tra chịu ảnh hưởng trên đúng binary và ID image. Mọi lần trượt và chạy lại đều phải còn trong lịch sử. Không công bố đạt nếu thiếu nhóm kiểm, lệch kết quả giữa driver hoặc không xác minh được nguồn báo cáo.
