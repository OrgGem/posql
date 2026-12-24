# G7 · Ma trận nghiệm thu trong lab

**Đã chấm 57/93 đường, giữ G6 trong lab.** [Kết quả và bằng chứng theo mã](results.md) áp dụng cho `a839330`. [Bản ban đầu](results-519a6cc.md) chưa đạt REG-07 và LOAD-07. Điều kiện dưới đây đã khóa tại `7e0c527` trước khi ghép. Dùng cùng [mẫu S/J/K, bộ F/L](workload.md). [11 ca staging](../g4/acceptance.md) vẫn mở.

## 12 mã quyết định

| Mã | Chủ trì và phối hợp | Điều kiện đạt | Bằng chứng D cần nhận |
|---|---|---|---|
| COMPAT-07 | D + A/B/C | Không cấu hình và `customers-v1` chạy được trên PG chỉ có Customers. Giữ đủ 17 ca G1–G3, nhóm 8 lỗi cũ, 22 ca REJ-06, G4–G6, byte G6 khi NOCOUNT tắt. Từ chối toàn bộ S/J/K mới trong hồ sơ cũ. Cấu hình sai chặn khởi động | Kết quả từng nhóm, phiên bản client, so sánh hai hồ sơ và hai schema |
| SES-07 | A + B/D | Đúng chuỗi hai phiên và kết nối lại, kể cả SET lặp và SET sai. Phiên mới OFF. S1/S2 trả chính xác tên, kiểu, giá trị. S3/S4 không tạo result set. Lệnh S không gọi PG sau đăng nhập, không đổi cache | Byte TDS, kiểm tra trên SqlClient, bộ đếm trước và sau, số lần gọi executor trong test |
| JOIN-07 | B + C/D | J1/J2 trả đúng F, L và các bộ biên. Đủ từng cột và từng OrderId đúng một lần khi dữ liệu ổn định, 11 hoặc 4 trang kể cả rỗng. Mốc là khóa đơn, không mất đơn thứ hai của cùng khách. Bind TOP trước WHERE khi đảo khai báo | SQL mong đợi và kiểu bind trong fixture, báo cáo so sánh từng trang với danh sách của D và PG trực tiếp |
| TYPE-07 | A + B/C/D | Đúng tên, thứ tự, nullability, độ dài, kiểu CLR và byte của cả 5 cột kể cả khi rỗng. BITN phân biệt false, true, NULL. ISNULL giữ số âm, 0 và thay đúng NULL. K1/K2 trả 1 hàng int, kể cả số 0. Tràn int4 và quá 50 đơn vị UTF-16 đi theo lỗi 50002 | Kiểm tra byte, SqlClient, PG, phép thử biên và lỗi mô phỏng ghi nhãn riêng |
| REJ-07 | B + A/D | Đạt 24 ca bên dưới và giữ toàn bộ ca cũ. 50001 cho mỗi yêu cầu hợp lệ về khung, không gửi tới PG, không thay cờ phiên, đọc tiếp được | Mã từng ca, số lần bị từ chối, gọi executor, số hàng và kết quả hai lệnh đối chứng |
| MAP-07 | C + B/D | Kiểm tra role, quyền, cột, PK và OID của cả hai bảng trước khi đọc, kể cả TOP 0, COUNT và kết quả rỗng. Chặn khi mất SELECT, dư quyền ghi cấp cột, sai kiểu, nullable, khóa hoặc mapping. Bỏ bản ghi chỉ có ở bảng con | Kiểm từng bảng riêng trên phiên nóng, `/ready`, metadata, lỗi và xác nhận không trả dữ liệu sai |
| LIVE-07 | C + B/D | Thay dữ liệu giữa trang đúng mẫu F. Thay từng bảng cùng tên nhưng OID khác phải kiểm lại. Đổi giá trị cùng dạng thì dùng lại statement, đổi SQL/nguồn/OID thì chuẩn bị mới. Không lẫn cache giữa phiên | Số prepare, bộ OID trước và sau, bằng chứng trên hai kết nối, EXPLAIN cho J và K |
| CAN-07 | A + C/D | ATTENTION và mất kết nối khi chờ khóa Orders, khi đã gửi một phần trang và ghi bị chặn. Giữ ca CAN-04/06. Không ACK trong gói dở, không chốt trang sai, phiên khác đọc được. Dọn dưới 3 giây khi TLS hợp lệ, tối đa 7 giây khi đường hủy không xác minh được TLS | Mốc thời gian, trạng thái ghi và chờ khóa thực, tình trạng kết nối và khóa trước và sau |
| OPS-07 | D + A/C | Hồi quy build, hai hồ sơ trên binary và image không đặc quyền, TLS hai chặng, sai CA/tên, giới hạn phiên, đo lường, SIGTERM và kiểm tra log đạt. Mất Orders chỉ làm readiness của sales-v2 thất bại. Các đường đo dọn phiên và khóa thử trong 5 giây | Bản ghi build, image ID, probe, số liệu trước và sau, cấu hình đã lọc |
| REG-07 | D + A/B/C | [Đo hồi quy](benchmark.md) qua 6 đường hiệu chuẩn G5, 27 REG-06, 24 LOAD-06, thêm 6 hiệu chuẩn G6 và 6 đường cùng RPC. Đạt mọi ngưỡng trên cùng ứng viên | Manifest, trạng thái, từng lượt và kết quả chấm, mã băm ứng viên và đối chứng |
| LOAD-07 | D + B/C | [Đo tập L](benchmark.md) qua 24 đường, 12 cặp, đủ mẫu, không lỗi, đúng tổng lệnh và hàng, từng cặp đạt ngưỡng. Không lấy G6 làm đối chứng JOIN | PG trực tiếp và PoSQL cùng dữ liệu, phân vị từng vị trí và cả lượt, tốc độ, CPU, RSS |
| BACK-07 | D + A/B/C | Thực hiện đủ kịch bản dưới đây. Khôi phục mẫu cũ qua G6, không phát lại J/K, không còn phiên và khóa thử | Diễn biến theo đồng hồ đơn điệu, lỗi dự kiến, thời gian khôi phục và dọn tiến trình |

## REJ-07 · 24 ca bổ sung

Trong `sales-v2`, mỗi mục ngăn bằng dấu phẩy trong cột phải là một yêu cầu riêng, thay đúng một thuộc tính của mẫu gốc. Ký hiệu số tương ứng thứ tự trái sang phải. Mỗi yêu cầu phải là một khung TDS hợp lệ. Với ca dư hoặc thiếu bind dùng fixture RPC khi driver không tạo được khung mong muốn.

| Mã | Mẫu | Bốn trường hợp |
|---|---|---|
| R01–R04 | S | SET NOCOUNT với giá trị khác ON/OFF, SET kèm SELECT thứ hai, DB_NAME có đối số, @@VERSION kèm FROM |
| R05–R08 | S | SERVERPROPERTY, SET TRANSACTION ISOLATION LEVEL, S1 qua RPC có tham số, SET có comment xen giữa token |
| R09–R12 | J1 | LEFT JOIN, CROSS JOIN, ON trỏ sai khóa, thêm phép nối thứ hai |
| R13–R16 | J1 | Id mơ hồ không kèm bí danh, nguồn ngoài ánh xạ, ORDER BY c.Id, ISNULL dạng chuỗi |
| R17–R20 | J2 | TOP NULL, `@take=1001`, thiếu @after, dư tham số chưa dùng |
| R21–R24 | K1 | `COUNT(DISTINCT o.Id)`, `COUNT(o.Id)`, thêm GROUP BY, thêm OVER |

Trước và sau nhóm, đọc J1 cỡ 2 trên cùng phiên. Bắt đầu đo sau S3. Tổng chênh lệch là 24 lỗi từ chối, 2 truy vấn dữ liệu bắt đầu, 4 hàng, 0 lỗi thực thi và 0 lệnh phiên thành công. Cờ NOCOUNT vẫn bật. Giữ TYPE-01 `COUNT(*)` trên Customers đơn và TYPE-02 `ISNULL(CAST(...))` trong nhóm âm tính cũ. B kiểm thêm TOP âm, hàm lồng, sai bí danh, hint, ghi và nhiều câu ghép ở unit test, tách khỏi phép đếm 24.

## CAN-07 · Đồng bộ tình huống chờ

- Chặn Orders bằng kết nối quản trị riêng. Xác nhận truy vấn chờ khóa thứ hai sau khi đã khóa Customers. Gửi ATTENTION và lặp lại bằng ngắt kết nối, kiểm cả hai khóa được giải phóng. Phiên Y phải đọc được Customers.
- Ca truyền dở dùng dữ liệu đủ rộng và client ngừng đọc. Chỉ bắt đầu tính giờ khi có bằng chứng đã gửi hàng đầu và thao tác ghi đang chờ. Khi cần đồng thời chờ PG, dùng điểm đồng bộ trong phép thử như CAN-06. Chứng minh bằng trạng thái thực, không dựa vào sleep hoặc giả định kế hoạch JOIN.
- Kiểm tra độc lập lỗi sau một hàng, lỗi TLS trên kết nối hủy và tín hiệu đến muộn. Với đường ghi dở không thể báo lỗi an toàn, đóng phiên. D tính từ lúc gửi hủy hoặc ngắt đến khi lệnh và khóa thử biến mất. Không hạ mức xác minh TLS.

## BACK-07 · Dừng và quay lui

1. Dừng cấp lượt mới ngay khi sai dữ liệu, quyền, TLS, hủy không an toàn hoặc vượt ngân sách. Lưu đường vi phạm. Tắt S/J/K tại client, đánh dấu tác vụ đơn hàng chưa hoàn tất. Không thay bằng kết quả Customers.
2. Dùng hai tiến trình, hai cổng loopback, hai role SELECT riêng và PG tạm. Chuẩn bị G6 `22b6e86` với mẫu Customers đã biết. Kiểm tra readiness và chứng chỉ trước khi rút ứng viên. G6 chỉ cần quyền Customers.
3. Gửi SIGTERM tới G7 khi đang giữ một phiên. Ghi thời điểm ngừng nhận kết nối, readiness 503 trong thời gian rút phiên và thời điểm dọn xong. Không cho nhận phiên mới. Giới hạn rút phiên trong lab là 10 giây.
4. Mở phiên SqlClient mới trên G6, yêu cầu lần đọc đúng 256 khách đầu tiên trong 10 giây tính từ SIGTERM. Đo thời gian này riêng. Chạy lại một lượt G6 độc lập trên 2.501 khách với cỡ 256, đủ 11 yêu cầu. Xác nhận mẫu JOIN bị từ chối. Sau khi đóng client, kiểm tra 0 phiên và khóa thử trong 5 giây.

D công bố đạt khi đủ 12 mã trên một bản, không có ca bắt buộc bị bỏ qua và đủ bằng chứng sạch. Khi chưa đủ, giữ G6 trong lab, ghi mã chưa đạt, giao lại chủ trì. Đổi binary phải chạy lại hồi quy và phép đo trên bản mới. Không dùng kết quả lab để đóng Q-01, Q-03 hay Q-04.
