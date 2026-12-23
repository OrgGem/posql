# G5 · Thiết kế phép đo

Đã bổ sung bộ đo ba đường cho lab Customers. Giữ lệnh LOAD-01 hai đường để kiểm tra tương thích. Số liệu báo cáo theo từng lần chạy, phiên bản và cấu hình.

## Cách chạy lại trên Linux

Bắt đầu từ checkout sạch của ứng viên. Xem [phụ thuộc và các lệnh hồi quy](../../README.md), gồm `tests/smoke.py` và `tests/g4.py`. Dùng thư mục ngoài repo để lưu kết quả, mỗi lần chạy dùng tên mới. Ghi lại mã commit của cả hai checkout cùng SHA-256 để đối chiếu. Không đổi mã, client hoặc binary giữa các bước.

```bash
set -eu
base=753cbb18b086a13251af773b3f97837cd030e13e
run=$(mktemp -d)
echo "$run"
git worktree add --detach "$run/base" "$base"
test "$(git -C "$run/base" rev-parse HEAD)" = "$base"
(cd "$run/base" && CARGO_TARGET_DIR="$run/target-g4" cargo build --release --locked --bin posql-server)
g4="$run/target-g4/release/posql-server"
export CARGO_TARGET_DIR="$run/target-g5"
cargo build --release --locked --bin posql-server --example pg_load
dotnet restore --locked-mode tests/clients/dotnet
dotnet build --no-restore tests/clients/dotnet
dotnet build --no-restore -c Release tests/clients/dotnet
python3 -m unittest discover -s tests
python3 -u tests/g5_lab.py --g4 "$g4" --out "$run/lab.json"
python3 -u tests/g5_load.py probe --g4 "$g4" --out "$run/probe"
python3 -u tests/g5_load.py calibrate --g4 "$g4" --out "$run/calibration"
python3 -u tests/g5_load.py diagnose --g4 "$g4" --out "$run/diagnose"
python3 -u tests/g5_load.py full --g4 "$g4" --calibration "$run/calibration" --out "$run/full"
```

- [Bộ thử chức năng G5](../../tests/g5_lab.py) chạy 1 phiên riêng, xen kẽ truy vấn nhỏ và truy vấn bảng trong 2 giây, bỏ qua làm nóng để thấy lần chuẩn bị đầu. Đo riêng khi tắt và bật `POSQL_PROFILE=1` trên các bảng 1/16/256/1.000 hàng, rồi chỉ Id và Name dài 25 emoji tại 256 hàng. Dòng PG chỉ ghép theo thứ tự trong phiên duy nhất này. Ca BACK-05 dùng hai role, hai cổng, chứng chỉ và TLS cả hai chặng. Chỉ chạy trong PostgreSQL tạm.
- [Bộ đo tải](../../tests/g5_load.py) dùng `probe` để xác minh 15 trường hợp, kể cả bảng rỗng. `calibrate` bắt buộc cùng binary G4 ở cả hai vị trí. Trong kết quả đối chứng, nhãn `g5` chỉ vị trí thứ hai. `variant --candidate /đường/dẫn/binary` thử 3 cặp tại 10 phiên, 256 hàng. `diagnose` đo 48 đường và `quick` thử lịch 27 đường ngắn. Chỉ `full` xét ngưỡng tải G5.
- Bản `full` đọc lại cả 6 đường đối chứng, kiểm tra SHA của hai client và G4, cấu hình, lịch, phiên bản và checkout sạch. Kết quả tải có trường `scope`. Đối chứng thiếu hoặc sai môi trường khiến lệnh dừng. Nếu vẫn chạy sau một đối chứng nhiễu, kết quả chỉ phục vụ chẩn đoán và bắt buộc trả mã lỗi. Thay đổi cấu hình hay binary phải chạy lại loạt liên quan.
- Mỗi tiến trình gateway được giới hạn đúng số client dự kiến. Kiểm tra `posql_max_sessions`, số phiên đang hoạt động, số lần từ chối, bắt đầu, hoàn tất và số hàng qua `/metrics` ở ranh giới cửa sổ. G4 không có bộ đếm lũy kế số lần mở và đóng. Kết hợp trần cứng với quan sát PG mỗi giây, client không dùng pooling hay retry và xác nhận dọn cả hai đầu trong 5 giây. Máy đo không gọi `/ready` trong cửa sổ tải vì probe mở kết nối riêng.
- [Workflow G5](../../.github/workflows/g5.yml) chỉ chạy thủ công. Dùng hai thư mục build riêng và cùng runner, dừng nếu đối chứng không đạt. Job này kiểm tra dữ liệu, quay lui và tải. [Workflow thường](../../.github/workflows/gateway.yml) tiếp tục chạy hồi quy, kiểm tra image và LOAD-01. Không so số đo từ hai máy khác nhau.

Đọc `progress.json` trong thư mục đang chạy, `trials.jsonl` chứa các đường đã hoàn tất. Cả hai ghi qua tệp tạm rồi đổi tên. Ctrl+C hoặc SIGTERM ghi trạng thái gián đoạn. Khi tiến trình mất đột ngột, không dùng tệp chưa có kết luận để duyệt. `result.json` lưu các tỷ số theo lượt và lý do không đạt. Kết luận giữ ứng viên cần đối chiếu thêm các ca chức năng và vận hành.

## Mốc có thể tái hiện

- Dùng hai checkout độc lập cho [G4 trên GitHub](https://github.com/OrgGem/posql/commit/753cbb18b086a13251af773b3f97837cd030e13e) và SHA ứng viên. Chuẩn bị binary Rust Release với lockfile, mỗi bản có `CARGO_TARGET_DIR` riêng. Kiểm tra SHA-256 của binary trước và sau lần đo. Không ghi đè hai bản khi script tự build.
- Dùng cùng một bản client .NET Release, Microsoft.Data.SqlClient 6.1.8, cùng script, fixture và ví dụ PG trực tiếp cho cả hai phiên bản. Client bổ sung đồng hồ đo hàng đầu phải chạy được với G4. Khóa cả revision của bộ thử và của dịch vụ.
- PostgreSQL 17 chạy trong container tạm trên cùng máy Linux. Ghi digest, phiên bản PG, cấu hình, CPU, RAM, giới hạn tài nguyên, phiên bản Rust, .NET, TLS và hệ điều hành. Dùng cùng role đọc, schema, khóa, chứng chỉ và bản dữ liệu trong một lượt. Chạy ANALYZE sau khi nạp dữ liệu. Loại các job build và tải nền khỏi cửa sổ đo.
- Hồ sơ dài giữ TLS phía TDS, PG loopback không TLS như LOAD-01. Chạy kiểm tra TLS hai chặng trong lab tách biệt, gồm truy vấn, probe và hủy. Không dùng đường truyền rõ ngoài loopback. Không trộn kết quả hai cấu hình TLS.
- Dữ liệu lịch sử ở `docs/evidence/g4/2da85b7/load.json` là lượt dài. `docs/evidence/g4/f9c76b8/load.json` là lượt ngắn. Hai bộ có thời lượng khác nhau. Xem [số liệu gốc](../g4/results.md) để tra từng lượt.

## Ba câu hỏi cần tách

| Phép thử | Biến thay đổi | Những gì phải giữ nguyên |
|---|---|---|
| Đọc hết 256 hàng có nhanh hơn G4 không? | Chỉ binary gateway G4 hoặc G5 | Cùng SqlClient, lệnh, dữ liệu, kiểm tra metadata, số phiên, máy và khoảng đo |
| Tốn thời gian trước hay sau hàng đầu? | 1, 16, 256, 1.000 hàng bằng cách đổi kích thước bảng tạm | Cùng SQL bảng, cột, ORDER BY, driver và kiểu dữ liệu. Chạy riêng ngoài hồ sơ dài |
| Vì sao chậm? | Mỗi lần đổi đúng một yếu tố như độ rộng hàng, UTF-16, prepare hoặc kiểu ghi | Cùng cỡ dữ liệu và truy vấn đối chứng. Đo riêng từng bước rồi kiểm lại từ client |

Câu chuẩn dùng SQLBatch. Với bảng rỗng, kỳ vọng không có hàng, vẫn có hai cột và DONE thành công. Với 1.001 hàng, yêu cầu không có TOP phải báo 50002 sau 1.000 hàng, đóng phiên và hủy kết quả dở. Các ca biên này dùng để xác minh hành vi, không đưa vào phân vị tải thành công.

```sql
SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]
```

PG trực tiếp trong LOAD-01 dùng `ORDER BY customer_id`. Compiler hiện sinh `ORDER BY customer_id ASC NULLS FIRST`. Id là khóa chính nên thứ tự hàng giống nhau, nhưng cách thực thi của PG có thể khác. C cùng B đối chiếu thêm bằng SQL sinh ra nguyên văn dưới đây và `EXPLAIN (ANALYZE, BUFFERS)` trên PG tạm ngoài giờ đo. Giữ truy vấn trực tiếp của LOAD-01 để đối chiếu lịch sử.

```sql
SELECT customer_id AS "Id", customer_name AS "Name"
FROM ONLY public.customers ORDER BY customer_id ASC NULLS FIRST
```

Mỗi cỡ dữ liệu dùng dãy Id từ 1 tới n. Name của ba hàng đầu lần lượt là NULL, Huế, Đà Nẵng nếu có. Các hàng khác dùng `customer-<Id>`. SortKey giữ ba giá trị đầu của [bộ Customers](../g4/workload.md) và bằng Id ở các hàng sau. Thêm nhóm thử riêng chỉ chiếu Id và nhóm Name có ký tự ngoài BMP. Kiểm tra cả kiểu, tên, thứ tự cột và giá trị sau khi đọc hết. Không dùng `rows[0]` khi PG trả rỗng. Kiểm tra metadata qua statement đã chuẩn bị trong ca rỗng.

## Trình tự chạy

| Bước | Quy mô | Mục đích |
|---|---|---|
| Kiểm chứng đồng hồ | Cùng G4 ở cả hai vị trí, 10 phiên, 3 cặp, mỗi đường 15 giây làm nóng và 60 giây đo | Kiểm tra sai lệch do vị trí chạy và đo thời gian. Tối thiểu 7 phút 30 giây |
| Phân tích | 1 và 10 phiên, 1/16/256/1.000 hàng, cùng kịch bản bảng, 3 cặp G4 và biến thể. Mỗi đường 5 giây làm nóng và 15 giây đo | Tối thiểu 16 phút cho một biến thể đủ ma trận. Đo nhanh để loại giả thuyết, chưa xét đạt |
| CI nhanh | Giữ job LOAD-01 hiện tại với 3 giây làm nóng, 8 giây đo và ba lượt mỗi mức | Phát hiện lỗi sớm. Tối thiểu 198 giây hai đường, không so ngưỡng G5 bằng máy CI khác nhau |
| Nghiệm thu dài | 1, 5, 10 phiên × 3 lượt × 3 đường × (60 + 300) giây | 27 lần chạy nối tiếp, tối thiểu 162 phút. Job thủ công riêng có hạn 240 phút, chưa tính vào CI mỗi push |

Ở bước kiểm chứng, cần ít nhất 2/3 cặp có chênh lệch p95 tương đối trong ±5% và không cặp nào vượt ±10%. Nếu sai lệch lớn, kiểm tra CPU, giới hạn máy, tải nền, độ ổn định của PG và chi phí thu số liệu. Khi chưa ổn định, giữ trạng thái chưa đủ bằng chứng. Chạy đo chi tiết bật và tắt riêng để biết ảnh hưởng. Tắt các bộ thu chẩn đoán tốn chi phí khi chấm kết quả cuối.

Mỗi lượt dài gồm ba lần chạy nối tiếp. Dùng một tiến trình gateway mới cho mỗi lần đo qua gateway. Đảo thứ tự để mỗi đường đứng đầu, giữa và cuối đúng một lần ở mỗi mức phiên.

| Lượt ở từng mức | Thứ nhất | Thứ hai | Thứ ba |
|---|---|---|---|
| 1 | PG trực tiếp | G4 | G5 |
| 2 | G5 | PG trực tiếp | G4 |
| 3 | G4 | G5 | PG trực tiếp |

Hồ sơ dài xen kẽ `SELECT 1 AS [Value]` và câu đọc 256 hàng theo đúng G4. Chỉ bắt đầu sau khi mọi client đã mở kết nối. Chờ tất cả làm nóng xong rồi bắt đầu đo, ghi cả thời gian thực đến khi cặp cuối hoàn tất. Không tính mẫu làm nóng. Giữ cách tính LOAD-01 cho PG và G5 trong cùng lượt. Chỉ dùng chung bằng chứng khi đủ toàn bộ kiểm tra của LOAD-01. Nếu bộ chạy mới thay đổi cách đo hoặc điều kiện, chạy lại LOAD-01 riêng.

## Điểm đặt đồng hồ và dữ liệu đầu ra

| Lớp | Điểm bắt đầu và kết thúc | Chủ trì |
|---|---|---|
| Client | Trước tạo SqlCommand tới lần ReadAsync đầu trả hàng, sau đó tới khi đã kiểm hết hàng, NextResultAsync và đóng reader. Lưu thêm độ dài đoạn sau hàng đầu trên cùng yêu cầu | D |
| Compiler | Từ nhận yêu cầu đã giải mã tới QueryPlan hoặc lỗi. Đo riêng token hóa và parse. Đo phân giải, gắn bind cùng sinh SQL do các thao tác xen kẽ | B |
| PostgreSQL | BEGIN, chờ LOCK, kiểm tra catalog, prepare, có hàng đầu, giải mã, chờ chỗ trong kênh, hết stream và COMMIT | C |
| TDS | Chờ hàng, mã hóa, số byte và gói, chờ ghi TLS, ghi xong hàng đầu và gửi token cuối | A |

Dùng đồng hồ đơn điệu trong từng tiến trình. Không trừ hai phân vị để suy ra thời gian một công đoạn. Tính từng khoảng trên cùng mẫu rồi mới lấy phân vị. Các bước PG và TDS có thể chồng lấn, không cộng các thời lượng này thành thời gian đầu cuối. Histogram hàng đầu tại server bắt đầu sau compile, khác mốc client. Mã phiên và yêu cầu chỉ dùng cho log đã lọc trong lab. Không dùng chúng làm nhãn Prometheus, không lưu SQL thô, bind hay bí mật.

- **Độ trễ.** Ghi n, p50, p95, p99 theo phương pháp thứ hạng gần nhất trên cùng loại truy vấn, đường, số phiên và lượt. Lấy phần tử thứ `ceil(p × n)` với thứ tự bắt đầu từ 1. Không trung bình các p95. Tập rỗng không có thời gian hàng đầu.
- **Thông lượng.** Ghi riêng số yêu cầu 256 hàng mỗi giây và số hàng mỗi giây. Mẫu số là thời gian đo thực của đường đang xét. Ghi cả số truy vấn hỗn hợp theo cửa sổ cấu hình để đối chiếu G4. Ghi riêng thời gian mở tiến trình và phiên.
- **Tài nguyên.** Ghi RSS cao nhất của tiến trình trong mỗi lần chạy. Đo chênh CPU người dùng và hệ thống tại hai đầu cửa sổ đo, loại phần làm nóng. Chuẩn hóa theo 1.000 hàng đã đọc thành công với cùng hỗn hợp truy vấn. CPU cũ của G4 gồm làm nóng nên không dùng để xét ngưỡng mới. Quan sát phiên PG đúng role lúc bắt đầu, mỗi giây và khi dọn xong. Áp trần cứng đúng số client và kiểm tra số phiên cùng bộ đếm từ chối ở gateway.
- **Tiến độ.** D xuất trạng thái mỗi 30 giây kể cả khi chưa có mẫu hoàn chỉnh. Hiển thị lượt trên 27, đường, số phiên, làm nóng hay đang đo, thời gian đã qua, giờ dự kiến và lần ghi gần nhất. Ghi JSON nguyên tử sau mỗi đường, kèm trạng thái chạy, đạt, lỗi hoặc gián đoạn. Bản thiếu đường không được coi là đạt.

Lưu tại `docs/evidence/g5/<sha>/<run-id>/` sau khi chạy. Gồm `manifest.json` ghi môi trường, phiên bản, lịch và cấu hình, `trials.jsonl` ghi từng đường, `progress.json` ghi trạng thái, `checks.log` ghi hồi quy và `decision.md` ghi kết luận theo [ma trận G5](acceptance.md). Giữ riêng dấu vết lần lỗi. Không thay bằng số liệu từ lần tốt hơn. Quay lại [kế hoạch G5](../g5.md).
