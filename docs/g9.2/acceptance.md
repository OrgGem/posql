# Nghiệm thu G9.2 · Đọc dữ liệu qua ba client

**Phạm vi review** — Theo [giới hạn G9.2](../g9.2.md#giới-hạn-kế-hoạch-và-review), chỉ kiểm tính đầy đủ và khả năng tái hiện các ca dự kiến ở đây. **Trạng thái ban đầu là chưa chạy.** Đây là điều kiện bàn giao cho [kế hoạch G9.2](../g9.2.md). [ADR 0008](../decisions/0008-g92.md) mô tả ngữ nghĩa dự kiến. Mọi số liệu dưới đây là yêu cầu cho bản Rust tương lai. Bằng chứng [G9.1](../g9/results.md) chỉ dùng so sánh.

## Đếm đúng nghiệp vụ

D khóa [dữ liệu và kết quả từng biến thể](cases.json) cùng với [10 ca G9.1](../../tests/clients/orm/cases.json) trước khi mở cú pháp. Dùng ba ứng dụng thử độc lập về tiến trình. LINQ và Dapper dùng Microsoft.Data.SqlClient 6.1.8. Tedious 18.6.1 cung cấp đường TDS thứ hai. Bắt đầu từ EF Core SQL Server 10.0.6, Dapper 2.1.66, .NET SDK 10.0.405, Node.js 24.22.3, Rust 1.95.0 và PG 17.12. Ghi riêng mọi thay đổi phiên bản.

| Mã | Tác vụ trong ứng dụng | Biến thể mỗi client | Kỳ vọng chính |
|---|---|---:|---|
| R01 | Tra Id bằng tham số | 3 | Tên Unicode, NULL, không có hàng |
| R02 | `OrderBy` và `Take` | 3 | TOP 0, 1 và 3 |
| R03 | `Skip` và `Take` | 4 | Các trang 2, 2, 1, 0 hàng. Giữ ca EF dùng chung tham số |
| R04 | Lọc Name bằng tham số, kiểm NULL, sắp theo Id rồi chiếu Id | 10 | So đúng ID theo thứ tự. Kiểm cả hai tên chỉ khác dấu cách cuối, dấu tiếng Việt, chữ thường, dạng tổ hợp, rỗng và emoji 50 đơn vị UTF-16 |
| R05 | `CountAsync()` toàn bảng hoặc sau lọc `RegionId == region` | 4 | Một hàng với số nguyên lần lượt 9, 4, 2, 0. Kiểm độc lập số hàng trả về và giá trị đếm |
| R06 | `Join` hoặc `LeftJoin` theo RegionId, lọc `c.Id <= max` và sắp theo `c.Id` | 4 | INNER với 4 và 1, LEFT với 4 và 1. Thứ tự cột Id, RegionId từ r.Id, Code, Active. NULL phía vùng khi khách chưa có vùng |

- **Dữ liệu.** R01–R03 dùng đúng ba hàng G9.1. R04–R06 dùng chín khách hàng cùng hai vùng, với FK thật. Dựng hai bộ riêng trong lab, cùng binary và cùng cấu hình format 2. Không thêm sáu hàng vào bộ phân trang cũ. Mỗi client phải thấy cùng trạng thái dữ liệu ban đầu. Không lấy kết quả do gateway sinh làm đáp án.
- **Quy tắc.** Tổng 6 × 3 = 18 tổ hợp, (10 + 18) × 3 = 84 biến thể. Một tổ hợp chỉ đạt khi khởi tạo, tất cả biến thể, giải mã và dọn đều đạt. Ghi từng trạng thái đạt, trượt, bị chặn hoặc chưa chạy. Ca không đến được sau lỗi login vẫn ở mẫu số. Từ chối đúng, lệnh chẩn đoán, thử lại và lần chạy trên image không thêm điểm.
- **Nguồn lệnh.** EF thực thi LINQ qua provider, ghi lệnh ở interceptor khi thực thi rồi đọc đối tượng. Dapper và Tedious phát lệnh tương đương qua SQLBatch hoặc RPC. Mọi giá trị thay đổi phải được bind. Với `IS NULL` và `IS NOT NULL`, ghi rõ khi SQL không cần bind. Kiểm cả chuỗi RPC đặt tên lẫn theo vị trí. Không tính lệnh SQL viết tay hoặc `ToQueryString()` vào LINQ.
- **Metadata.** Đọc metadata trước hàng đầu, kể cả rỗng. So thứ tự, nhãn do lệnh thực chỉ định, int, nvarchar(50), bit, độ dài, nullable, số tập kết quả và token kết thúc. R05 kiểm int nullable, không có tên khi không đặt alias. Dùng `GetSchemaTable()` và sự kiện cột của Tedious, đồng thời kiểm DTO hoặc scalar do client nhận. R06 cần so cả giá trị false với NULL của bool.
- **Đối chiếu G9.0.** Dùng riêng 10 khách hàng của [runner cũ](../../tests/clients/orm/run.py). Phát lại nguyên dạng năm lệnh LINQ và kiểu tham số tại [G9.1](../evidence/g9/4271fb7/comparison.json). G9.2 format 2 phải trả đúng 5/5, trong đó `linq-string` tìm tên không tồn tại và `linq-count` trả 10. Chạy thêm R04 dương để tránh coi truy vấn luôn rỗng là đúng. Cấu hình format 1 giữ 3/5, hai hồ sơ tĩnh giữ 0/5. Theo dõi `SELECT 1 AS [Value]` riêng. Không đổi điểm LINQ vì khác biệt ở SQL viết tay.

## Kiểm ngoài 84 biến thể

Mỗi dòng có một chủ trì. Bất kỳ hàng nào thiếu chứng cứ hoặc sai điều kiện đều chặn kết luận đạt.

| Mã · Chủ trì | Thao tác | Điều kiện đạt |
|---|---|---|
| RPC-92 · A | Dùng mẫu hai driver, n = 1, 50, 4.000, UTF-16 đúng biên, chuỗi rỗng, NULL và bind lặp. Thử khai báo 0, 4.001, quá dài, số byte lẻ, surrogate lỗi, U+0000, PLP dữ liệu, sai kiểu và tên trùng | Nhận đúng kiểu và giá trị hợp lệ. Thân RPC đủ khung nhưng ngoài hợp đồng trả 50001 trước executor. Khung bị cắt phải đóng an toàn. Không thay đổi giới hạn thông điệp |
| TEXT-92 · B | `Name = @p` với NULL có kiểu, `IS NULL`, dấu cách cuối, tab, chuỗi dài hơn 50 nhưng hợp lệ theo n, cột `project`, LIKE, chuỗi làm TOP | NULL so bằng không khớp, IS NULL trả Id 1. Không tự cắt tham số, gộp dấu hoặc đổi hoa thường. Từ chối phép chưa hỗ trợ. Mọi hằng dữ liệu nhận vị trí bind đúng |
| COUNT-92 · C | Đếm 0, 1 và 1.001 hàng. Kiểm ngưỡng int32 bằng phép ép kiểu PG cô lập và mô phỏng lỗi trong đường phản hồi. Thử COUNT(cột), COUNT_BIG, DISTINCT và GROUP BY | Ca 1.001 trả một giá trị 1.001. Tràn báo 50002, rollback, không có DONE thành công. Phân biệt mô phỏng với dữ liệu thật, không tuyên bố đã tạo hơn hai tỷ hàng |
| JOIN-92 · B | Thay alias, đảo toán hạng, tên Id mơ hồ, khóa không công bố, cột ẩn trong ON, WHERE hoặc ORDER BY, thiếu quan hệ, bảng thứ ba | Chỉ phép được duyệt chạy. 50001 không đến PG. Đối chiếu nullable khi LEFT, tập rỗng của INNER và cột Id cùng tên khác nguồn. Giữ một ca đổi tên vật lý qua TOML |
| PG-92 · C | Đảo thứ tự tên vật lý so với thứ tự JOIN, đổi từng OID cùng schema, bỏ FK hoặc tạo FK chưa validate, thu hồi SELECT từ từng bảng, đổi collation, cấp quyền ghi qua role | Cùng thứ tự khóa ở probe và query. Đổi OID hợp lệ chuẩn bị lại, dùng dữ liệu mới. PG sai hợp đồng trả 50002, `/ready` 503, không phát hàng. Kiểm phục hồi khi khôi phục quyền và cấu trúc |
| CACHE-92 · C | Trên một phiên, trộn int và chuỗi, lặp lệnh với giá trị khác, đổi n, nguồn, OID hoặc epoch | Dùng lại đúng khi chỉ đổi giá trị. Không tái dùng sai kiểu, cỡ hoặc nguồn. Phiên mới không thừa hưởng statement. Kiểm độc lập từng giá trị, không chỉ bộ đếm |
| RELOAD-92 · A | Chạy toàn bộ lịch đổi phiên bản bên dưới trên TLS, gồm ca từ chối và nạp đồng thời | Mỗi yêu cầu có đúng một epoch, không nhận lệnh mới trên phiên cũ, không giữ khóa công bố khi chờ PG |
| CANCEL-92 · A | ATTENTION và ngắt ở lúc chờ khóa, trước hàng đầu, giữa lúc phát kết quả, khi reload và SIGTERM. Kiểm lại giới hạn 1.000/1.001 | Không báo thành công giả, không phát lại. Xác nhận rollback hoặc loại PG. Lỗi muộn bỏ kết quả dở, đóng TDS. Sau dọn không còn kết nối, transaction hoặc khóa PG của ca thử |
| BACK-92 · D | Thử quay về binary và TOML format 1 từ [hồ sơ G9.1](../g9/runbook.md) với PG tương thích | Khôi phục readiness, R01–R03 đạt 9/9 và 30/30. Không tự chuyển compiler khi có câu lỗi |
| LAB-92 · D | Từ checkout sạch, chạy fmt, Clippy `-D warnings`, test Rust và Python, toàn bộ [53 bước chức năng](../../tests/g81_checks.py) tới `seal`, client cũ và mới, image từ source và offline | Ghi rõ test bỏ qua và bộ chạy riêng. Cả hai image cùng SHA qua kiểm cũ và ma trận G9.2 với cấu hình gắn chỉ đọc. Kiểm lại manifest, không chạy `screen`, PERF-08 hoặc staging |

## Lịch tái hiện RELOAD-92

D bố trí điểm đồng bộ trong kiểm thử Rust và khóa do fixture giữ, không suy thời điểm công bố từ thời gian ngủ. Chạy từng kịch bản với trạng thái đầu biết trước. Dùng một client độc lập để xác nhận phiên bản hiện hành.

1. Khởi động epoch E. Gửi lại tệp giống hệt hoặc chỉ đổi thứ tự khai báo. Giữ digest, epoch và các phiên. Tắt tùy chọn reload phải không tạo đường thay bản.
2. Gửi TOML hỏng, cấu hình sai role, đổi ID, đổi đích vật lý, `rename_from` sai hoặc đổi chính sách cột. Sau đó thử thiếu bảng, timeout kiểm PG và hủy trước COMMIT. Không công bố ứng viên. Bản E chỉ phục vụ khi kiểm chứng lại còn hợp lệ.
3. Bắt đầu một truy vấn đã nhận trên E, giữ ở bước đọc. Có thêm phiên nhàn rỗi và phiên đang đăng nhập. Nạp tệp hợp lệ thêm cột được duyệt. Chỉ sau COMMIT, phiên mới đọc cột mới ở E+1. Phiên nhàn rỗi đóng. Phiên đăng nhập dở hoàn tất nhất quán hoặc bị đóng. Không có lệnh bắt đầu trên E sau thời điểm công bố.
4. Lặp với đổi tên logic cùng ID và `rename_from` hợp lệ. Thử tái cấp tên cũ cho ID khác, đổi tên sai và gửi liên tiếp nhiều SIGHUP. Với mỗi lần công bố có đúng một lần tăng epoch. Bản cũ hoàn tất trong hạn hoặc bị hủy và dọn. Kết quả không trộn nhãn và dữ liệu chéo phiên bản.
5. Thu hồi quyền khi nạp lỗi, kiểm `/live`, `/ready`, tình trạng PG và đường từ chối. Dừng tiến trình trong lúc đang kiểm ứng viên. SIGTERM thắng, không còn công bố muộn. Hoàn tác thay đổi qua quy trình BACK-92.

## Hồ sơ bàn giao

D lưu dưới `docs/evidence/g9/<sha>/g9.2/` khi triển khai. Tách `manifest.json`, `matrix.json`, `comparison.json`, `guards.json`, `reload.json`, `images.json` và tham chiếu hồ sơ hồi quy. Manifest giữ SHA, trạng thái checkout, phiên bản, mã băm binary, TOML, dữ liệu, runner và lockfile, ID image, driver, lệnh và thời điểm UTC. Mỗi ca ghi mã, biến thể, client, trạng thái, giai đoạn, lỗi dự kiến và quan sát, metadata, số hàng, kết quả so sánh, epoch và dọn phiên. Ghi rõ ca mô phỏng. Không lưu bí mật, chuỗi kết nối, giá trị bind thực hoặc SQL chưa ẩn danh.

D xác minh lại từ một bản sao sạch và cập nhật [bảng trạng thái](../status.md#bàn-giao-g92). Các điểm số này mô tả dữ liệu tổng hợp. Việc đối chiếu với SQL Server thật và ứng dụng người dùng vẫn ở [lộ trình riêng](../roadmap.md).
