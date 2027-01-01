# G9.9 · Luồng C kiểm chứng biểu thức và thực thi PostgreSQL

## Giới hạn kế hoạch và review

- **Trạng thái** — Đề xuất C99.1–5 theo [giới hạn G9.9](../g9.9.md#giới-hạn-kế-hoạch-và-review). Review thiết kế và khả năng kiểm chứng. Chưa có kết quả triển khai.
- **Nhánh** — `plan/g9.9` từ `g98/integration@278d42c3d705f7eb1d6cfd6b6fd980cb219fb92d`. Khi chốt kế hoạch, tách `g99/c-postgres` từ SHA chung, đọc `review/g99/c-postgres` và giao D ghép vào `g99/integration`.
- **Phạm vi** — Rust trong `crates/posql-postgres`, kiểm độc lập catalog v9, một SELECT với biểu thức trên một bảng hoặc một INNER/LEFT JOIN theo FK. Python chỉ điều phối lab ngoài dịch vụ.
- **Loại trừ** — Giữ biên khối của v8. Chưa mở ghi, thêm tầng Include, SQL tùy ý hoặc kiểu số gần đúng cho phép toán mới. Hoãn PERF-08 và 207 đường. Staging mở 0/11.
- **Điều kiện** — Kế hoạch cần liên kết từng việc với đối chứng và ca bác bỏ. Khi triển khai, dùng kiểu từ D và [ADR 0015](../decisions/0015-g99.md) của B, giao A metadata, D bằng chứng trên đúng SHA.

## Trình tự và đường dẫn dự kiến

Các đường dẫn Rust bên dưới tính từ `crates/posql-postgres/src`.

| Việc | Bước | Thay đổi và tiêu chí để ghép |
|---|---|---|
| C99.1 | S0 | `catalog.rs`, `catalog/read.rs`. Dựng bảy bảng trên PostgreSQL 17.12 tạm qua TLS với `posql_reader`. Giữ truy vấn v8 trên v9, chặn bằng chứng thiếu, sai phiên bản hoặc trộn đường thực thi. |
| C99.2 | S1 | `catalog/read/`, `codec.rs`. R63–66 kiểm cột gốc, toán tử ngày trong SELECT và WHERE, kết quả trống và NULL. Giao A thứ tự, kiểu, nullable trước hàng đầu tiên. |
| C99.3 | S2–S3 | `catalog.rs`, `codec/numeric.rs`, `prepared.rs`. R67/68/70 rồi R69/71/72 kiểm phép tính, JOIN và bội số, so cả kiểu cột và hệ số nhị phân. |
| C99.4 | S4–S5 | `catalog_lab/expressions.rs`, `lib.rs`, `transaction.rs`. Chạy T99, đổi ánh xạ, kiểm quyền, cache, quy trình nhiều lần đọc và dọn giao dịch cùng A. |
| C99.5 | S6 | `tests/clients/orm/pg99.py` và `verify_c99.py` tại gốc repo. Kiểm đổi snapshot, quay lui v8 và hồ sơ ngoại tuyến. Giao D chạy lại trên bản ghép. |

## PG-99 · Chứng cứ độc lập và dữ liệu

C kiểm lại từ kiểu lõi và catalog, không dùng hàm suy kiểu hay SQL do B sinh để tính đáp án.

1. Trước BEGIN, kiểm `ReadProof` theo thứ tự nút và gốc SELECT/WHERE. Tự suy số đối số, kiểu, nullable, vị trí bind, `ReadOp` và `ComputeOp` của từng gốc. Chặn nút mồ côi, chu trình, con chung trái phép, slot sai kiểu, gốc mâu thuẫn với toán tử và thiếu phụ thuộc ẩn. Khi hai toán tử cùng kiểu bị tráo nhất quán, dùng đối chứng giá trị để phát hiện. Giữ ca 128/129 nút, sâu 16/17 và hai cha chung con.
2. Kiểm phân tuyến `RelationPlan` và các đường kế thừa, từ chối gắn phép mới lên v8, `BlockPlan` hoặc khối ngoài hợp đồng. Giữ hồi quy đếm theo cha và toàn câu trên một phiên, số hàng lần lượt `[6,6,1,6,6]`.
3. Trong `begin_locked`, khóa bảng theo thứ tự cố định và xác minh lại quyền đọc tối thiểu, PK/FK đã xác thực, miền giá trị, nullable, kiểu và typmod. Dựng lại danh sách OID/attnum kể cả cột chỉ dùng trong WHERE và ON. Bật `Checked::with_dependencies` cho v9, giữ `force_generic_plan` cho truy vấn có bind như v8.
4. Với dữ liệu cố định của D, tính kỳ vọng riêng bằng số nguyên Rust, lịch Gregorian và danh sách khóa theo thứ tự. Dùng [lệnh EF](commands.jsonl) làm đầu vào. Đối chiếu thêm bằng SELECT PG viết riêng với bind có kiểu. Đổi dữ liệu bằng phiên chủ lab, kiểm kết quả thay đổi rồi khôi phục.

## META-99 · Điều kiện tương thích

Đối chiếu RowDescription trước khi đọc, kể cả khi không có hàng. Cột trực tiếp phải khớp OID và attnum. Biểu thức mới phải có cả hai trường nguồn trống. Suy nullable từ cột và phép toán sau khi bù NULL bên phải LEFT JOIN.

| Đầu vào | Kết quả bắt buộc và ca phân biệt |
|---|---|
| R63–65 | `Price` trực tiếp giữ `numeric(12,2)`. DATEPART năm/tháng/ngày trả `int4`, CONVERT hoặc CAST từ `timestamp(3)` sang `date` giữ ngày địa phương. Thử NULL, năm 1 và 9999, 29/02/2024 và 23:59:59.999. |
| R66 và T99 | DATEDIFF(day) trả `int4` bằng ngày cuối trừ ngày đầu. Kiểm cùng ngày, chênh 1 ms qua nửa đêm theo hai chiều, NULL. Đổi múi giờ phiên PG phải giữ nguyên kết quả. |
| R67/68/72 | Hai `decimal(12,2)` cộng hoặc trừ cho `(13,2)`, nhân cho `(25,4)`. Kiểm số âm, số 0, ngưỡng bằng trong WHERE. Thử riêng bình phương `9999999999.99` bằng hệ số `i128` ở Rust/PG vì R68 loại sản phẩm 5. |
| R69 và T99 | CAST Quantity sang `decimal(12,2)` rồi nhân Price cho `(25,4)`. Nhân trực tiếp `int` với Price cho `(23,2)`. Cùng giá trị `0.10 × 3` phải phân biệt `0.3000` và `0.30`. Kiểm cả hai biên int4. |
| R70/71 và T99 | COALESCE với `0.0` bind `numeric(1,1)`, kết quả `(12,2)` luôn có giá trị. Hai toán hạng `(12,2)` chỉ có thể cho NULL nếu cả hai nullable. Phân biệt PaymentId vắng, Amount NULL và hai thanh toán cùng đơn. Phép cộng truyền NULL. |

PG có thể trả typmod `-1` cho biểu thức số. B ép kiểu cuối về đúng `numeric(p,s)` sau khi chứng minh phép tính chính xác. C yêu cầu `4 + (p << 16) + s` cho **mọi biểu thức số thập phân mới**, kể cả COALESCE. Khoanh ngoại lệ `-1` của `check_types` cho đường cũ. Thử bỏ cast, đổi scale hoặc đổi kiểu đầu ra khi tập rỗng. Với mỗi hàng, kiểm thêm `dscale`, miền hệ số và chữ số thừa trong codec. Không dựa vào ép kiểu PG để làm tròn giá trị sai.

Đối chiếu thêm [tám câu T99](tsql.json) bằng dữ liệu thật của fixture và các biến thể RPC do D chốt.

- T99.01/02/07 đảo thứ tự ngày, lọc trên ngày NULL và lồng CAST trong DATEPART. Đòi chênh lệch âm cho T99.01 và đúng khóa 3 cho T99.07.
- T99.03/04 xác nhận phép cộng trên Payment 103 ra NULL và giá dòng (103,1) cho hệ số 30 ở scale 2.
- T99.05/06 dùng CAST của Id hoặc cột bảng bên kia làm nhánh dự phòng. T99.08 kết hợp hai COALESCE, giữ dòng của đơn 103 với PaymentId NULL và tổng 0.00.

## CACHE-99 và SNAP-99

- Lặp từng ca trên phiên lạnh rồi nóng. Cùng hình dạng, đổi giá trị bind phải tái sử dụng statement và thấy dữ liệu mới. Đổi toán tử, kiểu, thứ tự nguồn, bằng chứng, digest, epoch, OID hoặc attnum ẩn phải loại khả năng dùng nhầm. Giữ một ô SELECT, không lưu giá trị hoặc quyết định quyền.
- Dùng lại `pg98.py` làm mẫu. Thu hồi SELECT, cấp thừa quyền ghi, đổi `numeric(12,2)` thành `numeric(13,2)`, đổi `timestamp(3)` thành `timestamp(6)`, làm FK mất xác thực. Mỗi lần đổi phải bị chặn trước dữ liệu dù bộ lọc loại hết hàng. Khôi phục và thử lại.
- Chạy với tên vật lý khác, thay bảng cùng tên và chuyển vị trí cột ẩn. Ghi rõ lần prepare, hit và lần loại bỏ. Cùng A kiểm từ chối epoch cũ, nạp chéo phiên bản và khởi động lại bằng v8. Truy vấn v8 cũ phải chạy lại, phép riêng của v9 bị chặn.

## LIFE-99 · Kiểm theo vòng đời

[Review C98](https://github.com/OrgGem/posql/blob/cf8d9d10a14171bcc65ac3e221bee31d71135240/REVIEW.md) ghi nhận quan sát lúc idle có thể bỏ sót khóa ngắn. Giữ kiểm cuối phiên, thêm các điểm đồng bộ trong Rust chỉ dưới `cfg(test)` và tính năng `catalog-lab`. Dùng kênh hữu hạn, xác nhận từng bước theo mã phiên và lệnh, hạn chờ riêng. Hết hạn hoặc mất sự kiện làm hỏng ca kiểm.

1. Chặn sau khi có khóa và khi kênh gửi hàng đầy. Phiên chủ kiểm đúng PID và thử `ACCESS EXCLUSIVE NOWAIT` trong giao dịch riêng trên từng bảng nguồn, đòi SQLSTATE `55P03` rồi rollback. Thử chiều ngược lại khi reader chờ khóa do chủ giữ.
2. Chạy thành công, hủy TLS, timeout, mất consumer, drop future và biên 1.000/1.001 hàng. Ghi đường `ReadTransaction::finish` hoặc `Drop`, xác nhận COMMIT hay ROLLBACK hoàn tất. Ghép với ca ATTENTION của A trên TDS, tách dấu vết nội bộ khỏi phép thử client.
3. Giữ tác vụ rollback trước khi hoàn tất. Lần `Session::execute` kế tiếp phải chờ ở `Cleanup::wait`, kể cả sau khi hủy một lần chờ. Thả chốt rollback nhưng giữ chốt ngay trước BEGIN mới. Kiểm rollback đã xong và lấy được khóa độc quyền, nhả khóa rồi cho lệnh kế tiếp chạy. Lỗi dọn phải cấm dùng lại phiên.
4. Kiểm không còn giao dịch, khóa hay phiên reader sau đóng. Bộ kiểm phải bác dấu vết thiếu kết thúc, kết thúc hai lần hoặc BEGIN mới quá sớm. Phạm vi bằng chứng là các thứ tự đã cưỡng bức trong lab.

## Bàn giao và LOAD-01

- Giao D hồ sơ PG-99, CACHE-99, LIFE-99, SNAP-99 theo SHA, phiên bản PG, TLS, băm fixture, mã kiểm, metadata, hàng, thứ tự sự kiện và số phiên cuối. Bác hồ sơ thiếu ca, trùng khóa, sai nguồn hoặc sai thứ tự. Ghi kết quả vào [bàn giao C](../streams/c-postgres.md).
- [REG-98 đang đạt 52/53 bước](../g9.8/results.md#load-01). C hỗ trợ D đối chiếu đường trực tiếp và gateway cùng điều kiện. Chẩn đoán riêng thời gian khóa, catalog, prepare, đọc hàng và kết thúc giao dịch cùng A. Tắt chẩn đoán khi chấm, giữ mọi lần đo, không suy nguyên nhân từ riêng p95.
- D giữ cấu hình mặc định 1/4 giây làm nóng/đo, ba lượt cho từng mức 1/5/10 client, chênh lệch p95 truy vấn nhỏ tối đa 10 ms **từng lượt**. CI 3/8 giây ghi riêng. Nếu trượt, ghi rõ bước mở. Không đổi ngưỡng hoặc thêm bộ đo dài.
