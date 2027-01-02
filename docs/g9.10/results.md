# G9.10 · Kết quả lọc theo danh sách khóa

[Kế hoạch và giới hạn](../g9.10.md) · [Cách tính](acceptance.md#cách-tính-kết-quả) · [Tái lập](runbook.md) · [Bàn giao](../status.md#bàn-giao-g910) · [Manifest](../evidence/g9/fa4b6f2/g9.10/manifest.json)

**Chức năng đạt trong lab, REG-910 còn mở.** Kết quả kiểm tra gồm 972/972 lượt ứng dụng, 30/30 quy trình, 20/20 lượt T-SQL riêng và 16/16 CTE. [Hồi quy](#hồi-quy) đạt 51/53. Chưa chốt toàn mốc.

## Phạm vi

Ứng viên Rust `fa4b6f279ae78cd96afbb82de7886bd3a6917534` tích hợp A `d5a6176`, B `1d08604`, C `916755d` và D `fca88da` từ `plan/g9.10@dd4dd74`. [Hợp đồng v0.17](../contracts.md#v017--chg-017) chỉ bật với [catalog format 10](../../crates/posql-catalog/src/lab-v10.toml) trong profile `catalog-v1`. Dùng PostgreSQL 17.12 tạm, TLS cả hai chặng, một request tại một thời điểm, tắt MARS và pooling. Release mặc định và bản quan sát có SHA-256 riêng.

**Ứng dụng được gì.** Sau khi lấy danh sách khóa từ một lần đọc, ứng dụng có thể truyền danh sách đó vào bộ lọc của lần đọc kế tiếp. Lệnh EF Core 10 có thể dùng các tham số int đã đệm hoặc truyền một mảng qua NVARCHAR. Gateway kiểm cây có kiểu, dùng slot scalar hoặc int4[] và giữ đúng xử lý NULL của từng dạng. Thử nghiệm dùng EF Core 10.0.6 và Dapper 2.1.66 qua SqlClient 6.1.8, cùng driver độc lập Tedious 18.6.1.

**Giới hạn.** Tối đa 32 đối số dữ liệu RPC và 32 slot PG tính cả hằng, hai lần OPENJSON, mỗi mảng 0–256 int32 hoặc null. Một JOIN theo FK đã khai báo trên đường danh sách. Chưa có JSON làm bảng tùy ý, danh sách chuỗi, TVP, ghi, migration, transaction do client điều khiển, proc, batch nhiều câu hoặc MARS. Không thử với SQL Server hay dữ liệu ứng dụng thực. Không suy ra phần trăm tương thích chung. Hoãn PERF-08, `screen` và 207 đường. Staging mở 0/11.

## Từ tiền kiểm đến S6

| Bước | Bằng chứng trong lab |
|---|---|
| S0 | [Release v9](../evidence/g9/fa4b6f2/g9.10/development/base.json), [ứng viên v9](../evidence/g9/fa4b6f2/g9.10/development/s0-9.json) và [v10 sau ghép adapter](../evidence/g9/fa4b6f2/g9.10/development/s0-10.json) cùng đạt 11/32 mỗi client và 4/20 T910. Lần bật v10 trước khi nhận C trả 50002 ở R73.01. Adapter `fd384f1` giải quyết sự lệch phiên bản |
| S1 | [Mở IN rời](../evidence/g9/fa4b6f2/g9.10/development/stage1.json) đưa R75.03 qua 30 bind. Mỗi client đạt 12/32, T910 đạt 8/20 |
| S2–4 | [Một bản ghép](../evidence/g9/fa4b6f2/g9.10/development/stage4.json) tại `4e11410` kiểm các nhóm lồng nhau R73–77, R73–79, R73–80. Từng client đạt 20/20, 28/28 và 32/32. Các tổng này chồng lấp |
| S5 | [Sáu quy trình mới](../evidence/g9/fa4b6f2/g9.10/development/stage5.json) và [biên EF, dữ liệu đổi](../evidence/g9/fa4b6f2/g9.10/development/dstage5.json). [Mapping thay thế](../evidence/g9/fa4b6f2/g9.10/development/compose-probe.json) gồm tám bảng |
| S6 | Dừng sớm lượt `ff7c628` trước phần chấm thời gian sau khi phát hiện kiểm nullable, nguồn và thứ tự chưa đủ trước BEGIN. [Sửa tại C](../../crates/posql-postgres/src/catalog/read.rs) bằng cách kiểm cùng cây trên snapshot, rồi kiểm vật lý dưới khóa. [Test đột biến](../../crates/posql-postgres/src/catalog/read/tests/collections.rs) yêu cầu từ chối ở bước đầu. Chạy lại từ đầu trên `fa4b6f2`. Không dùng báo cáo của ứng viên cũ để tính điểm |

## Ứng dụng

[Báo cáo Release](../evidence/g9/fa4b6f2/g9.10/matrix910.json) so theo từng ID, client, câu lệnh, giá trị bind, kiểu và thứ tự. R73–R80 thêm 96 lần đọc, trong đó có 33 lần đã chạy được trước đó. 63 lần mới qua gồm ba lần R75.03 và 60 lần R76–80. Mười lệnh T-SQL độc lập được chạy qua Dapper và Tedious, tính riêng.

| Nhóm | Kết quả trên v10 |
|---|---|
| APP-910 | 80 mã × ba client. 876 lượt cũ + 96 lượt của bộ mới = 972 lượt, 2.394 hàng, 222 tập rỗng |
| T910 | 20/20, 54 hàng. T910.05–08 cùng mảng `[101,null]` trả lần lượt 0, 2, 4, 2 hàng |
| FLOW-910 | 30 quy trình, 120 bước, 81 liên kết. Sáu quy trình mới lấy khóa từ kết quả trước, gồm bước khử lặp của F09 và đọc cột thứ hai của F10 |
| CTE | 16 lệnh riêng giữ từ các mốc trước |
| [COMPOSE và REJ](../evidence/g9/fa4b6f2/g9.10/compose910.json) | 107 yêu cầu trên mapping tám bảng, gồm 26 lệnh bị chặn và 26 lần đọc tiếp đúng trên cùng phiên |
| [RPC](../evidence/g9/fa4b6f2/g9.10/rpc910.json) | 116 lệnh nhận ở v10, 432 hàng. [v9](../evidence/g9/fa4b6f2/g9.10/rpc910v9.json) chỉ nhận 37, 175 hàng |
| [LIFE](../evidence/g9/fa4b6f2/g9.10/life910.json) | 16 ACK trên dây, 8 sự kiện flush trên bản quan sát. Thử chờ khóa và truyền, mất kết nối, timeout, giới hạn hàng và byte, NOCOUNT, drain và reload |
| [PG, CACHE, SNAP](../evidence/g9/fa4b6f2/g9.10/pg910.json) | 50 mốc, 8 báo cáo sửa sai bị bác. Kiểm đổi quyền và nguồn dưới khóa, FK, kiểu, OID, attnum và bind mới khi dùng lại statement |

### Đối chứng và bản đóng gói

[Bảng so từng ID](../evidence/g9/fa4b6f2/g9.10/summary910.json) xác nhận 11 lượt giữ nguyên và 21 lượt mở mới **cho mỗi client**. [Ứng viên chạy format 9](../evidence/g9/fa4b6f2/g9.10/format9.json) khớp [Release G9.9 ghim](../evidence/g9/fa4b6f2/g9.10/rollback910.json). Hai bộ đều giữ 876 lượt cũ, 16 CTE và ranh giới 50001 của R73–80.

[Image nguồn](../evidence/g9/fa4b6f2/g9.10/image910-source.json) và [image ngoại tuyến](../evidence/g9/fa4b6f2/g9.10/image910-offline.json) qua từng format 1–10 với 30, 84, 180, 324, 420, 516, 660, 756, 876 và 972 lượt tương ứng. Từ format 5 có thêm 16 CTE. Cả hai cùng qua `customers-v1` và `sales-v2` với TLS, readiness và SIGTERM. Không cộng các lần chạy lại bằng image vào APP-910.

### Kiểu và giới hạn trên dây

- Trong [32 lệnh LINQ](commands.jsonl), R75.03 mở rộng 21 giá trị thành 30 bind. Khi có 31–33 giá trị, EF gửi 40 đối số. Gateway bác bằng 50001 và nhận được lệnh chuẩn kế tiếp. Ứng dụng phải chọn cách truyền trước khi gửi.
- [Probe provider](acceptance.md#tiền-kiểm-và-s0) gặp InvalidCastException trước interceptor với `int?[] {101,null,101}` ở chế độ JSON. Các phép T-SQL kiểm NULL trong mảng chạy riêng. Không tính lỗi trước khi gửi vào số lần từ chối của dịch vụ.
- [WIDTH-910](../evidence/g9/fa4b6f2/g9.10/width910.json) dùng [Tedious](width.mjs) với độ dài tự suy. 4.000 đơn vị UTF-16 vào NVARCHAR(4000) cho kết quả đúng. 4.001 đơn vị được gửi đủ 8.002 byte qua PLP với khai báo NVARCHAR(MAX). Gateway trả 50001, số truy vấn bắt đầu không tăng. Lệnh 4.000 đơn vị tiếp theo vẫn chạy trên cùng PID và trả khóa mới. Đây là phép kiểm bổ sung từ [nhánh tích hợp](width.py) chạy trên Release S6.

### Quy trình và quay lui

[ROLLBACK-910](../evidence/g9/fa4b6f2/g9.10/drain910.json) giữ cùng PostgreSQL. Để phân biệt truyền khóa thật với phát lại đáp án, [fixture F10](drain.py) đổi khách của đơn 101 và 106. Lần gọi R75.02 kế tiếp loại đúng khách 3 và 5, R80.03 nhận tập khóa thay đổi. Cả ba client được so từng lệnh, tham số và kết quả. Hoàn dữ liệu trước khi thử quay lui.

Trên cùng bảy bảng, v10 xử lý 116 lệnh và trả 432 hàng. Sau khi dừng v10, Release v9 ghim và catalog v9 xử lý 37 lệnh, trả 175 hàng và bác đúng 79 lệnh bằng 50001. Cả hai lần SIGTERM khi đang chờ khóa đều trả đủ chín khóa rồi đóng phiên. Định danh cụm, tiến trình PostgreSQL, OID bảng và nội dung bảy bảng giữ nguyên trong cặp chạy. Không có phiên còn lại.

## Hồi quy

Fmt, Clippy với cảnh báo là lỗi và doc test đều đạt. Rust mặc định đạt 441 test, [đủ feature](../evidence/g9/fa4b6f2/g9.10/features.json) đạt 449. Hai cấu hình có test chung nên không cộng hai tổng. 17 ca đánh dấu ignored ở cấu hình đủ feature được gọi trong các nhóm chẩn đoán, PG và vòng đời riêng. Python đạt 97 test. [Runbook](runbook.md) phân biệt kiểm chứng hồ sơ với nghiệm thu toàn mốc.

[Chẩn đoán lúc phát triển](../evidence/g9/fa4b6f2/g9.10/development/quick-diag.json) chạy riêng bước 19 rồi 20. Bước 19 hoàn tất 690 truy vấn tính trong cửa sổ đo. Bước 20 trên G7 ghi nhận 8 PID có lỗi `statement timeout` trong PostgreSQL. Đây là bằng chứng của lần tái hiện, chưa đủ để quy cùng nguyên nhân cho cả hai lần dừng ở G9.9. Hash client phát triển khác client lịch sử.

[LOAD-01 chẩn đoán](../evidence/g9/fa4b6f2/g9.10/development/load-diag.json) ở 10 client cho p95 nhỏ 8,084 ms qua gateway và 6,384 ms trực tiếp, chênh 1,700 ms. Thời gian chuẩn bị phía PostgreSQL của câu nhỏ có p95 3,514 ms tính cả làm nóng. Đây là các cửa sổ khác nhau. Chưa có bằng chứng quy đỉnh cũ cho việc chuẩn bị lặp. Giữ cơ chế chuẩn bị `NoTable` và cache của profile tĩnh. [Hai phép chẩn đoán](regression.md) không thay kết quả chấm.

**Bước quick đạt 32/32.** [Lịch chính thức](../evidence/g9/fa4b6f2/regression/quick/manifest.json), [mẫu theo thứ tự](../evidence/g9/fa4b6f2/regression/quick/trials.jsonl) và [kết quả](../evidence/g9/fa4b6f2/regression/quick/result.json) thuộc một lần chạy riêng. Giữ G7 gốc và TLS, làm nóng 1 giây, đo 2 giây. Tổng cộng 14.530 yêu cầu và 6.145.695 hàng đã kiểm. Không có lỗi hay từ chối. Mỗi bước về 0 phiên và 0 khóa, lâu nhất 44,5 ms. Đây là kiểm tra chức năng ngắn với `scored=false`.

Bước 19 trên ứng viên thu 641 mẫu với p95 83,672 ms. Bước 20 trên G7 có 10 mẫu với p95 4.812,057 ms. Số đo phía client bao gồm cả thời gian ngoài PostgreSQL. Trên [tập một triệu đơn](../evidence/g9/fa4b6f2/regression/plans/million-after.json), hai bản cùng trả đúng 2.512 hàng. G7 có một nút Sort trên từng trang, ứng viên không có Sort ở cả bốn trang. Giữ nguyên timeout, đối chứng và chỉ mục.

**REG-910 còn mở ở 51/53.** [Cả 53 bước](../evidence/g9/fa4b6f2/regression/checks.json) đã chạy một lần trên cùng ứng viên. Khi `g5-lab` trượt, D giữ kết quả và dùng `--resume` chạy các bước độc lập sau khi kết thúc các lab khác. Các bước 25–53 chạy tách biệt. Không niêm phong coverage. [REG-99](../g9.9/results.md#hồi-quy) giữ nguyên kết luận lịch sử. Hai bước hỏng trên bản trước đều qua ở bản mới, nhưng có hai bước khác trượt.

| Bước | Kết quả trên `fa4b6f2` | Bàn giao |
|---|---|---|
| [LOAD-01 mặc định](../evidence/g9/fa4b6f2/regression/legacy/load-default.json) | 9/9, đỉnh chênh p95 9,588 ms, 0 lỗi | Đã qua bước trượt ở G9.9. Tiếp tục giữ ngưỡng 10 ms |
| [LOAD-01 CI](../evidence/g9/fa4b6f2/regression/legacy/load-ci.json) | 8/9, 0 lỗi. Ở 10 client lượt 1, p95 nhỏ qua TDS 20,848 ms và trực tiếp 5,225 ms, chênh 15,623 ms. Hai lượt tiếp theo chênh 2,753 và 7,927 ms | D đối chiếu cả hai driver theo từng khoảng đo. A và C thu thời gian chờ, chuẩn bị và flush theo yêu cầu trước khi quyết định thay đổi. Chưa xác định nguyên nhân |
| [BACK-05 trong g5-lab](../evidence/g9/fa4b6f2/g9.10/retries/g5-lab-1/error.json) | 12 chẩn đoán đạt. Đọc lại được 256 hàng, ứng viên thoát thành công và PG về 0 phiên nhưng vượt hạn tổng 10 giây. Harness không xuất JSON thành công hoặc số ms khi quá hạn | A và D tách thời gian khởi động client, probe, chờ phiên và thu dọn. Ở ứng viên kế tiếp, cô lập từ trước bước này. Không tăng thời hạn |

[Máy lab](../evidence/g9/fa4b6f2/g9.10/machine.json) có quota bốn CPU. BACK-05 trượt khi chạy đồng thời các nhóm ứng dụng và image. Khoảng đo bao gồm khởi chạy các client, truy vấn vào G4 và lấy trạng thái qua Docker. Chưa đủ dữ liệu tách riêng độ trễ của dịch vụ. File [kết quả các nhóm](../evidence/g9/fa4b6f2/g9.10/runs.json) lưu lịch và hash log, không lưu thông tin đăng nhập.

**Chẩn đoán sau khi chấm.** [G5 chạy riêng](../evidence/g9/fa4b6f2/g9.10/drain-g5.json) đọc được 256 hàng sau 9.038,4 ms và dọn xong sau 9.474,1 ms. Dưới hạn 525,9 ms. Dữ liệu này chưa chứng minh tải đồng thời là nguyên nhân duy nhất của lần trượt. [Cặp 19–20 với đúng client lưu từ G9.9](../evidence/g9/fa4b6f2/g9.10/pinned-quick.json) đều hoàn tất, không ghi nhận lỗi PG. Hai tệp này nằm ngoài 53 bước và không thay điểm.

[Kiểm ngoại tuyến](verify.py) đạt khi dùng `--evidence-only`. Chế độ yêu cầu đạt toàn bộ trả mã 1 cho `ci` và `g5-lab`. Chỉ chốt mốc sau khi cả hai đạt theo tiêu chí gốc trên một ứng viên sạch.
