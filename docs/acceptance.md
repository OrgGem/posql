# Ma trận kiểm thử và bằng chứng

**21-12-2026 · G3 kỹ thuật đạt 17/17 ca trên dữ liệu Customers.** Đã chạy lại 6 ca G1, 7 ca G2 và 4 ca G3. Trong đó 16 ca qua `tests/smoke.py`, một ca qua `tests/load.py`. Các ca từ chối xác nhận gateway trả lỗi đúng thiết kế. Chưa đối chiếu trên máy chủ SQL Server, chưa nghiệm thu tác vụ của ứng dụng thật.

**Môi trường** gồm Rust 1.95.0, sqlparser 0.64.0, tokio-postgres 0.7.19, .NET SDK 10.0.405, Microsoft.Data.SqlClient 6.1.8 và PostgreSQL 17.12. Chạy tại thư mục gốc theo [README](../README.md). Định dạng, Clippy với cảnh báo thành lỗi, 31 unit test (15 TDS, 10 compiler, 6 PostgreSQL), kiểm tra tài liệu Rust và PostgreSQL cơ bản đều đạt. SQL tham chiếu khớp từng dòng.

**Kiểm tra bản bàn giao.** Trong gói mã nguồn, chạy `sha256sum -c docs/evidence/g3/SHA256SUMS` để đối chiếu 28 tệp mã, cấu hình build, SQL tham chiếu và kiểm thử. SHA-256 của danh sách tệp bắt đầu bằng `f58259e32dd7`. Dùng mã này khi bàn giao bản chưa có commit. Cùng thư mục có `tests.log`, `load.log` và `load.json`. Các tài khoản và chứng chỉ trong bộ thử chỉ tồn tại tạm thời.

## Bộ ca bắt buộc

| Mã | Điều kiện | Kỳ vọng khi nghiệm thu | Hiện có |
|---|---|---|---|
| NET-01 | Mở SqlClient với CA thử nghiệm được tin cậy | OpenAsync thành công, TLS, phiên đúng database và quyền | Đạt · SqlClient |
| NET-02 | Sai tên chứng chỉ, sai mật khẩu, database ngoài quyền, mỗi lần sai một điều kiện | Cả ba kết nối đều thất bại, không giữ kết nối PG thừa | Đạt · SqlClient |
| SEL-01 | `SELECT 1 AS [Value]` qua SQLBatch | Cột Value, System.Int32, GetInt32 trả 1. Có trace thực thi PG cùng requestId | Đạt · SqlClient |
| SEL-02 | `SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]` | Đúng tên và thứ tự, hàng 1 có NULL, hàng 2 có Huế, hàng 3 có Đà Nẵng. Đọc tiếp truy vấn không có hàng vẫn có schema | Đạt · SqlClient |
| SEL-03 | Bên tạo dữ liệu đổi tên hàng 2 sang Hà Nội rồi commit ở DB tạm, đọc lại cùng phiên autocommit | Tên mới đến client. Tạo lại fixture khi chạy lại bộ thử | Đạt · SqlClient |
| ERR-01 | Ngắt backend thử nghiệm khi có phiên, thử đọc tiếp | Lỗi hoặc đóng phiên, không có kết quả cố định, không rò kết nối | Đạt · SqlClient |
| RPC-01 | [Mẫu có TOP và bind](contracts.md) với 0, 1, NULL | Lần lượt trả Id (1,2), (2,3), không có hàng. Khai báo int kể cả khi NULL. Lặp với tham số thiếu phải báo lỗi | Đạt · SqlClient |
| RPC-02 | `SELECT @p + @p AS Total` với @p int bằng 7 | Cùng vị trí bind `$1`, Total là int bằng 14. Kiểm tra plan lẫn dữ liệu | Đạt · SqlClient |
| ORD-01 | `TOP (1) Id` theo SortKey tăng, sau đó Id tăng | Id bằng 1 do NULL đứng trước, kể cả khi PG mặc định khác | Đạt · SqlClient |
| REJ-01 | SELECT có NOLOCK, SELECT INTO hoặc gọi hàm chưa duyệt | Từ chối từng trường hợp trước executor, không bỏ qua hint hay thực hiện tác dụng phụ | Đạt · SqlClient |
| REJ-02 | `SELECT 1; DELETE FROM dbo.Customers` | Từ chối toàn batch, không hàng nào được gửi, không statement nghiệp vụ nào tới PG | Đạt · SqlClient |
| TYPE-01 | `COUNT(*)` trên ba hàng | v0.3 mặc định từ chối. Nếu mở qua thay đổi hợp đồng, trả int 3, kiểm tra cả overflow | Đạt · từ chối 50001 |
| TYPE-02 | `ISNULL(CAST(NULL AS varchar(3)), 'abcdef')` | v0.3 mặc định từ chối. Nếu mở qua thay đổi hợp đồng, trả abc và varchar(3) | Đạt · từ chối 50001 |
| SES-01 | Hai phiên đồng thời. Hủy một lệnh chậm bằng SqlCommand.Cancel, sau đó truy vấn lại | Phiên còn lại không bị ảnh hưởng. Phiên bị hủy tiếp tục chính xác hoặc bị đóng rõ ràng. Không còn truy vấn mồ côi | Đạt · hủy, đóng phiên và dọn PG |
| SES-02 | Đổi mapping hoặc kiểu cột giữa hai lần đọc trong DB tạm | Không gửi metadata sai, phiên cũ bị từ chối nếu không còn khớp. Phiên mới dùng mapping đã duyệt | Đạt · SqlClient |
| ERR-02 | Làm gián đoạn luồng sau hàng đầu và thử client đọc chậm | Không kết thúc thành công sau lỗi, không phát lại, không tích lũy toàn result set. Giải phóng tài nguyên | Đạt · lỗi sau 1.000 hàng |
| LOAD-01 | Thử tải chỉ đọc ở 1, 5 và 10 phiên nếu đủ ngân sách | Báo cáo p50/p95, số lỗi, bộ nhớ, kết nối và đối chiếu với truy cập tokio-postgres trực tiếp | Đạt · 9 lượt đối chiếu |

## Kết quả qua driver

- **G1 và G2.** Sai mật khẩu hoặc database trả 18456. Client từ chối chứng chỉ sai tên. Trước khi thay dữ liệu chỉ còn một kết nối reader. Đổi Huế thành Hà Nội ở kết nối quản trị và commit, phiên cũ thấy dữ liệu mới. Tập rỗng vẫn có metadata. SQLBatch nhiều gói và RPC với cờ 0x02 đều qua. Sau khi dừng PG, SELECT 1 nhận 50002.
- **SES-01.** Phiên quản trị giữ ACCESS EXCLUSIVE. Bộ thử xác nhận 2 reader và đúng 1 lệnh bị chặn qua `pg_blocking_pids` và `pg_stat_activity`. Phiên còn lại trả 3 trong lúc chờ. Từ khi bắt đầu truy vấn đến khi `SqlCommand.Cancel()` hoàn tất và kiểm tra dọn phiên mất 27 ms. Gateway ghi `pg_cancel_sent=true`. Phiên đã hủy không thực hiện được lệnh khác. Còn 1 reader và 0 lệnh bị chặn trước khi thả khóa. Lặp lại nhưng để hết hạn PG, nhận 50002 và xác nhận dọn phiên sau 5.022 ms. Chưa thử hủy khi bộ ghi TLS bị chặn hoàn toàn.
- **SES-02.** Khi SortKey đổi từ integer sang varchar, truy vấn dùng SortKey để sắp xếp nhưng chỉ chiếu Id bị từ chối với 50002. Khôi phục schema, phiên mới đọc đúng ba hàng.
- **ERR-02.** Client đọc chậm, kiểm tra lần lượt từng Id và chuỗi Unicode của 1.000 hàng. Ca TOP thành công. Với 1.001 hàng, client nhận đúng 1.000 hàng theo thứ tự rồi gặp 50002. Phiên lỗi bị đóng, không có lần lặp hoặc kết thúc thành công. Phiên còn lại đọc đúng sau dọn dữ liệu. Unit test kiểm tra kênh đầy ngừng yêu cầu hàng tiếp theo và người đọc biến mất.
- **Quay lui ngoài 17 mã ca.** Hai gateway cùng binary dùng hai cổng và hai role PG. Client đọc cùng ba hàng qua cổng ban đầu và cổng thử. Sau khi thu hồi SELECT của role thử, cổng thử trả 50002. Dừng gateway thử, quay về cổng ban đầu, xác nhận ba hàng và 0 phiên của role thử. Phạm vi là cấu hình cục bộ, chưa diễn tập thay binary hay hệ thống thật.

## Đo tải LOAD-01

Để tái hiện lần bàn giao, chạy `python3 tests/load.py --warmup 3 --duration 8 > /tmp/posql-g3-load.json` trên Linux. Dùng cùng PostgreSQL tạm và dữ liệu cho cả hai đường. Mỗi mức 1, 5 và 10 phiên có ba lượt so sánh, luân phiên đường chạy trước. Mỗi đường làm nóng 3 giây rồi đo 8 giây. Lệnh mặc định rút ngắn còn 1 giây và 4 giây. Tùy chọn `--full` làm nóng 60 giây và đo 300 giây mỗi đường, ba lượt. Chưa chạy hồ sơ dài.

Mỗi phiên xen kẽ `SELECT 1 AS [Value]` với đọc 256 cặp Id/Name theo Id. Đồng hồ đo từ khi gửi truy vấn đến khi kiểm tra hết metadata, hàng và giá trị. Thời gian khởi động tiến trình client và mở các kết nối được lưu riêng ở `setup_ms`. Từng lượt dùng phân vị theo hạng gần nhất trên toàn bộ mẫu của các phiên. So sánh SqlClient qua TLS và gateway với tokio-postgres trực tiếp bao gồm khác biệt giữa hai driver và hai giao thức. Không thể tách riêng chi phí gateway từ phép đo này.

**Điều kiện kỹ thuật** gồm mức tăng p95 của truy vấn nhỏ tối đa 10 ms trong từng lượt, kết quả đúng, số phiên reader quan sát không vượt mức yêu cầu và trở về 0 sau khi kết thúc. Dùng Linux VmHWM để đo đỉnh RSS của riêng tiến trình gateway. Số kết nối được lấy mẫu khi mở, mỗi giây và sau khi đóng. Chưa xác lập SLA hoặc ngưỡng cho truy vấn 256 hàng.

Các cột thời gian trình bày **p50 / p95** theo mili giây. Δ p95 là chênh lệch giữa gateway và PG trực tiếp cho truy vấn nhỏ trong cùng lượt. RSS tính bằng KiB.

| Phiên · lượt | Nhỏ qua PG | Nhỏ qua PoSQL | Δ p95 | 256 hàng qua PG | 256 hàng qua PoSQL | RSS |
|---|---|---|---|---|---|---|
| 1 · 1 | 0,476 / 1,442 | 0,923 / 2,144 | 0,702 | 0,702 / 1,755 | 3,863 / 6,794 | 10.632 |
| 1 · 2 | 0,408 / 1,075 | 0,944 / 3,259 | 2,184 | 0,624 / 1,380 | 4,016 / 9,201 | 10.644 |
| 1 · 3 | 0,499 / 1,764 | 0,898 / 2,753 | 0,989 | 0,726 / 2,055 | 3,836 / 7,635 | 10.484 |
| 5 · 1 | 1,170 / 3,488 | 2,111 / 5,274 | 1,786 | 1,525 / 4,197 | 7,707 / 15,662 | 11.272 |
| 5 · 2 | 1,131 / 3,241 | 2,042 / 4,485 | 1,244 | 1,467 / 3,725 | 7,571 / 12,872 | 11.128 |
| 5 · 3 | 1,083 / 2,583 | 2,064 / 4,349 | 1,766 | 1,423 / 3,020 | 7,578 / 12,998 | 11.164 |
| 10 · 1 | 1,579 / 3,566 | 3,025 / 6,273 | 2,707 | 1,941 / 4,121 | 10,508 / 16,858 | 11.688 |
| 10 · 2 | 1,687 / 4,643 | 3,032 / 6,361 | 1,718 | 2,060 / 5,267 | 10,555 / 17,436 | 11.736 |
| 10 · 3 | 1,542 / 3,268 | 2,893 / 6,184 | 2,916 | 1,916 / 3,761 | 10,375 / 16,938 | 11.672 |

**9/9 lượt đạt.** Đã kiểm tra 63.688 truy vấn qua gateway và 218.770 truy vấn trực tiếp trong thời gian đo. Không có lỗi kiểm tra dữ liệu hoặc vượt ngân sách phiên. Số phiên reader sau mỗi đường chạy đều bằng 0. Đỉnh RSS gateway là 11.736 KiB. Mức tăng p95 lớn nhất của truy vấn nhỏ là 2,916 ms ở 10 phiên, lượt 3. Với 256 hàng, p95 qua gateway cao nhất là 17,436 ms. Các mức tải có thời gian chạy bằng nhau nên số mẫu thu được khác nhau.

Khởi động client và mở phiên mất 14,710–50,140 ms khi vào PG trực tiếp và 391,770–544,310 ms khi qua gateway. Thời gian này bao gồm khởi động runtime. Chưa đo riêng handshake, chi phí catalog hay tác động của môi trường mạng thật.

## Chạy lại phần PostgreSQL

[SQL tham chiếu](examples/pg-reference.sql) tạo bảng thường trong database trống và tạo role không có quyền login. Tất cả thay đổi nằm trong giao dịch được rollback. Chỉ chạy trên PostgreSQL dùng một lần, bằng tài khoản tạo được role. Cấu hình bên dưới dùng Docker cục bộ ở thư mục gốc repo, không mở cổng và yêu cầu image `postgres:17-bookworm` có sẵn.

```bash
(
set -eu
local_docker() { env -u DOCKER_HOST -u DOCKER_CONTEXT -u DOCKER_TLS -u DOCKER_TLS_VERIFY -u DOCKER_CERT_PATH docker --host=unix:///var/run/docker.sock "$@"; }
POSTGRES_PASSWORD=$(openssl rand -hex 24)
export POSTGRES_PASSWORD
cid=$(local_docker run -d --pull=never --network none -e POSTGRES_PASSWORD postgres:17-bookworm)
trap 'local_docker rm -fv "$cid" >/dev/null' EXIT
for i in {1..60}; do if local_docker exec "$cid" pg_isready -h 127.0.0.1 -U postgres >/dev/null; then break; fi; sleep 1; done
local_docker exec -i "$cid" psql -X -U postgres -d postgres -Atq -P 'null=<NULL>' -v ON_ERROR_STOP=1 < docs/examples/pg-reference.sql
)
```

Kết quả tham chiếu của lần chạy ngày 21-12-2026, PostgreSQL 17.12, exit code 0. Dòng không có hàng của `EXECUTE customer_list(NULL)` không in dữ liệu ở chế độ này.

```text
17.12 (Debian 17.12-1.pgdg12+1)
1
1|<NULL>
2|Huế
2|Huế
3|Đà Nẵng
14
1
3|bigint
abcdef|abc
f
1|<NULL>
2|Hà Nội
```

`f` xác nhận reader không có quyền UPDATE trên bảng mẫu. Lần thay đổi dữ liệu trong script dùng chủ bảng trong cùng giao dịch. SEL-03 qua gateway phải dùng hai kết nối riêng và commit thay đổi. Các ca độc lập phải dùng lại dữ liệu ban đầu.

Các nguồn để đối chiếu gồm [COUNT](https://learn.microsoft.com/en-us/sql/t-sql/functions/count-transact-sql), [ISNULL](https://learn.microsoft.com/en-us/sql/t-sql/functions/isnull-transact-sql) và [thứ tự NULL của PostgreSQL](https://www.postgresql.org/docs/17/queries-order.html). Khi việc chạy SQL Server được mở lại, đối chiếu theo cùng fixture và lưu phiên bản máy chủ, collation, cờ phiên cùng bằng chứng riêng. Không tính ca từ chối đúng là tính năng SQL đã hỗ trợ.
