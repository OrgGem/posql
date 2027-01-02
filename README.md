# PoSQL · Cổng TDS cho PostgreSQL

**Làm việc từ G9.2** · [Hướng dẫn agent](AGENTS.md) · [Nhánh kế hoạch, nhánh code và review tự động](docs/branch-review.md) · [Sổ nhánh G9.2](docs/status.md#đồng-bộ-review-g92) · [Sổ nhánh G9.3](docs/status.md#đồng-bộ-review-g93)

**[G9.10 · Lọc theo danh sách khóa](docs/g9.10.md)**. Với [format 10](crates/posql-catalog/src/lab-v10.toml), EF Core, Dapper và Tedious có thể lấy khóa từ kết quả vừa đọc để lọc lệnh tiếp theo. Mỗi client đạt 32/32 lượt R73–80 trên `e5f193e`, tăng từ 11/32 ở v9. [Hồi quy 52/53](docs/g9.10/results.md#sau-review) còn mở ở đối chứng G7. Gateway hỗ trợ IN rời và một tập con OPENJSON cho mảng int32 hoặc null. [Kết quả chức năng và hồi quy còn mở](docs/g9.10/results.md) · [Tái lập](docs/g9.10/runbook.md) · [Bàn giao](docs/status.md#bàn-giao-g910) · [Giới hạn TDS](docs/g9.10/tds.md).

**[G9.9 · Biểu thức ngày và số tiền](docs/g9.9.md)**. Với [format 9](crates/posql-catalog/src/lab-v9.toml), EF Core, Dapper và Tedious lọc theo ngày, tính số ngày lịch, tính tiền qua JOIN và thay số tiền NULL. Mỗi client chạy đúng 40/40 ca R63–72 trên `4d7da84`, tăng từ 4/40 trên bản đối chứng. [876/876 lượt đọc, REG-99 còn mở ở 51/53](docs/g9.9/results.md) · [Tái lập](docs/g9.9/runbook.md) · [Bàn giao](docs/status.md#bàn-giao-g99) · [Quy tắc số và ngày](docs/decisions/0015-g99.md) · [Giới hạn Tedious khi số vượt độ chính xác của JavaScript](docs/g9.9/tds.md).

**[G9.8 · Tải quan hệ bằng Rust](docs/g9.8/results.md)**. EF Core, Dapper và Tedious đọc đúng **62 nghiệp vụ** trong lab, gồm 756 lượt đọc, 16 lượt CTE riêng và 18 quy trình. Ứng dụng có thể tải một trang khách kèm đầy đủ đơn, lọc danh sách con mà vẫn giữ cha, đi qua quan hệ tùy chọn, đếm và lấy giá trị đầu theo thứ tự. [Hồi quy 52/53](docs/g9.8/results.md#hồi-quy), LOAD-01 mặc định còn vượt ngưỡng. [Phạm vi đã kiểm](docs/g9/coverage.md) · [Tái lập trên checkout sạch](docs/g9.8/runbook.md) · [Tiến độ và bàn giao](docs/status.md#bàn-giao-g98).

Đặt `POSQL_SQL_PROFILE=catalog-v1` và trỏ `POSQL_CATALOG_FILE` tới [catalog format 9](crates/posql-catalog/src/lab-v9.toml) khi dùng [schema lab](tests/clients/orm/fixture95.py). Chỉ đọc các bảng và quan hệ được khai báo. Trần 1.000 hàng và 1 MiB tính trên hàng phẳng sau JOIN. Chưa hỗ trợ ghi, transaction do client mở hoặc thủ tục nghiệp vụ. Chưa xác nhận với SQL Server thật. Staging mở 0/11, PERF-08 và 207 đường tiếp tục hoãn.

**[G9.7 · Đọc ORM và T-SQL bằng Rust](docs/g9.7/results.md)**. EF Core LINQ, Dapper và Tedious đã đọc đúng 54 nghiệp vụ trong lab, gồm 660 lần đọc và 16 CTE riêng. Bốn quy trình trên mỗi client dùng dữ liệu từ lệnh trước để chạy lệnh sau. [Hồi quy đạt 51/53 bước](docs/g9.7/results.md#hồi-quy), hai bài LOAD-01 vượt ngưỡng độ trễ. [Phạm vi đã kiểm](docs/g9/coverage.md) · [Tái lập](docs/g9.7/runbook.md) · [Bàn giao](docs/status.md#bàn-giao-g97).

Ứng dụng còn dùng [format 7](crates/posql-catalog/src/lab-v7.toml) giữ cấu hình cũ. Khi chuyển format, khởi động tiến trình riêng. Xem [kiểm tra quay lui](docs/g9.8/runbook.md#dựng-và-chạy-trên-một-sha).

**[G9.6 · Đọc dữ liệu qua TDS bằng Rust](docs/g9.6/results.md)**. Đã kiểm 42 nghiệp vụ trên bảy bảng bằng EF Core LINQ, Dapper và Tedious. Đạt 516/516 lượt đọc và 16/16 CTE riêng. [Tra chức năng theo nghiệp vụ](docs/g9.6/results.md#kết-quả-từng-nghiệp-vụ) · [Giới hạn khi dùng với ứng dụng](docs/g9.6/results.md#khi-nào-dùng-được) · [Kiểm từ clone sạch](docs/g9.6/runbook.md) · [Bàn giao](docs/status.md#bàn-giao-g96).

Để thử v6, chọn `POSQL_SQL_PROFILE=catalog-v1` và `POSQL_CATALOG_FILE` trỏ đến [catalog format 6](crates/posql-catalog/src/lab-v6.toml) trên PostgreSQL đã chuẩn bị. Gateway hỗ trợ tập SELECT có giới hạn. Chưa đáp ứng ghi, transaction của client, thủ tục nghiệp vụ hoặc migration. [BENCH-96](docs/g9.6/results.md#bench-96) đã chạy đủ 937 lượt, chưa đạt hiệu năng. Staging mở 0/11.

**[G9.5 · Đọc qua TDS bằng Rust](docs/g9.5/results.md)**. EF Core LINQ, Dapper và Tedious đạt 420/420 biến thể trên bảy bảng. Dapper và Tedious chạy thêm 16/16 ca CTE. Lab đã kiểm mở rộng catalog bằng TOML và quay lui về G9.4. [BENCH-95 còn mở, 44/61 ô ổn định](docs/g9.5/comparisons.md) · [Cách kiểm lại](docs/g9.5/runbook.md) · [Nhánh và review](docs/status.md#đồng-bộ-review-g95).

**[G9.4 · Đọc hóa đơn qua TDS bằng Rust](docs/g9.4/results.md)** đã kiểm **324/324 biến thể** trên sáu bảng với EF Core LINQ, Dapper và Tedious. Format 4 hỗ trợ JOIN gồm cả tự nối, nhóm, HAVING, DISTINCT và các phép tập hợp có giới hạn. Xem [cách chạy](docs/g9.4/runbook.md), [BENCH-94](docs/performance/README.md), [nhánh và review](docs/status.md#đồng-bộ-review-g94) và [bàn giao](docs/status.md#bàn-giao-g94). Gateway vẫn chỉ đọc trong lab. Hoãn 207 đường PERF-08, staging mở 0/11.

**[G9.3 · Đọc dữ liệu có kiểu bằng Rust](docs/g9.3/results.md).** PoSQL nhận TDS qua TLS, phân giải T-SQL theo catalog rồi gửi SQL đã tham số hóa tới PostgreSQL. Trong lab, EF Core LINQ, Dapper và Tedious đọc đúng **180/180 biến thể** trên Customers, Regions và Products. Mỗi client chạy 14 nghiệp vụ từ tra cứu và phân trang đến lọc khoảng ngày, so giá và tính giá trị mặc định cho cột NULL.

Với G9.5, chọn `POSQL_SQL_PROFILE=catalog-v1` và trỏ `POSQL_CATALOG_FILE` tới [TOML format 5](crates/posql-catalog/src/lab-v5.toml) trên schema lab phù hợp. [Hướng dẫn G9.5](docs/g9.5/runbook.md) ghi cách kiểm quyền, thêm bảng và quay lui.

Với G9.3, dùng [TOML format 3](crates/posql-catalog/src/lab-v3.toml) sau khi kiểm quyền và ràng buộc. Xem [cách chạy và quay lui](docs/g9.3/runbook.md), [các lệnh LINQ](docs/g9.3/linq.md), [kiến trúc](docs/architecture.md), [bằng chứng](docs/g9.3/acceptance.md) và [bàn giao A–D](docs/status.md#bàn-giao-g93).

**Trước khi sử dụng với ứng dụng** hãy kiểm tra quy tắc so chuỗi. Catalog mẫu phân biệt hoa thường, dấu và cách mã hóa Unicode, chỉ bỏ dấu cách U+0020 cuối chuỗi khi so bằng. Nếu ứng dụng đang dùng collation không phân biệt hoa thường của SQL Server, kết quả có thể khác. Chỉ bật `text_ops = "eq_cs_as_space"` cho cột đã xác nhận quy tắc này.

Mặc định vẫn là `customers-v1`. Cùng hồ sơ `catalog-v1` có thể dùng [TOML format 2](crates/posql-catalog/src/lab-v2.toml) để mở [phạm vi G9.2](docs/contracts.md#v09--chg-009). [Format 1](docs/g9/results.md) giữ phạm vi đọc G9.1. Chưa hỗ trợ ghi, migrations, JOIN tổng quát hoặc thay thế SQL Server cho mọi ứng dụng. [Các mốc G9](docs/g9.md) · [Lộ trình G9–G15](docs/roadmap.md).

**[G8.1 · Chốt kiểm thử chức năng](docs/g8.1/results.md).** Đã xử lý hai góp ý về số liệu sau bản review `6655f71`. Đạt 53/53 bước chức năng, hồi quy và chẩn đoán trên `44854f0`. Tạm hoãn 207 đường để ưu tiên G9. PERF-08 vẫn mở, giữ G7 làm mốc lab, staging mở 0/11.

**[G8 · Bản review b5d0933](docs/g8/results.md) đạt 12/13 tiêu chí lab.** Đã đo 207 đường. [Giới hạn trước đăng nhập](docs/g8/admission.md) và [ORDER BY theo khóa chính](docs/g8/order-by.md) đạt kiểm tra chức năng. PERF-08 còn cặp vượt ngưỡng nên giữ G7 làm mốc lab. [Mức đáp ứng yêu cầu ban đầu](docs/g8/scope.md) · [Bàn giao bốn luồng](docs/status.md#bàn-giao-g8) · [Staging mở 0/11](docs/g4/acceptance.md).

**[G7 · Phiên và đơn hàng](docs/g7/results.md) · Đạt 12/12 tiêu chí lab trên `f31d5a7`.** Bản `f31d5a7` giảm số lần chờ PostgreSQL và gửi theo nhóm tối đa tám hàng. [Lần tối ưu trước](docs/g7/results-a839330.md) đạt 11/12. [Hồ sơ ban đầu](docs/g7/results-519a6cc.md) giữ đủ ba lượt vượt ngưỡng. Ở cấu hình mặc định `customers-v1`, ứng dụng giữ phạm vi G6. Bật `POSQL_SQL_PROFILE=sales-v2` trên gateway thử riêng để dùng [lệnh phiên, INNER JOIN, COUNT, ISNULL và bit](docs/g7/workload.md). Staging tiếp tục mở ở 0/11.

**PoC Rust với Microsoft.Data.SqlClient.** Ứng dụng .NET dùng Microsoft.Data.SqlClient kết nối đến PoSQL ở cổng 1433. Gateway viết bằng Rust nhận T-SQL, thực thi truy vấn đã kiểm tra trên PostgreSQL có sẵn và trả dữ liệu theo giao thức SQL Server.

**G6 đạt 10/10 tiêu chí trong lab Customers.** Ứng viên `22b6e86` hỗ trợ đọc 2.501 khách hàng theo từng trang bằng `TOP (@take)` và khóa Id. [Báo cáo nghiệm thu G6](docs/g6/results.md) ghi kết quả và quyết định giữ hay loại ứng viên. Xem [mẫu truy vấn](docs/g6/workload.md), [tiêu chí nghiệm thu](docs/g6/acceptance.md) và [lý do chọn phương án](docs/decisions/0002-pagination.md). Bản G5 hiện dùng TOP hằng.

**G5 đạt 10/10 tiêu chí trong lab Customers.** Ở 10 phiên, p95 đọc đủ 256 hàng giảm 29,3–42,2% so với G4 đo cùng điều kiện. Ứng viên `87487c0` dùng lại câu lệnh PostgreSQL trong từng phiên, kiểm tra lại quyền và schema mỗi lần đọc, mã hóa chuỗi UTF-16 trong một lượt. Xem [kết quả và quyết định](docs/g5/results.md), [G5 trên GitHub](https://github.com/OrgGem/posql/commit/316658d64fc55ce024c7e118ed583d2226f46cd1), [cách đo](docs/g5/benchmark.md) và [bàn giao bốn luồng](docs/status.md). Staging tiếp tục để mở.

**G4 đã triển khai phần kỹ thuật trong lab.** Có lọc theo khoảng với AND, kiểm tra NULL trên SortKey, TLS tới PG cho cả lệnh hủy, giới hạn phiên, kiểm tra sức khỏe, số liệu Prometheus và image Docker chạy không đặc quyền. Chưa chuyển lưu lượng thật. Xem [kết quả G4](docs/g4/results.md), [phiếu đầu vào](docs/g4/inputs.md) và [11 ca nghiệm thu staging](docs/g4/acceptance.md).

**Mốc lịch sử G4 · hồi quy G1–G3 đạt 17/17 ca.** 50 unit test Rust, 16 ca qua SqlClient và LOAD-01 đều đạt. Bài đo 108 phút kiểm tra 10.131.230 truy vấn ở 1, 5 và 10 phiên. Chênh lệch p95 cao nhất với truy vấn nhỏ là 2,899 ms. Xem [tiến độ và bàn giao](docs/status.md).

**Phạm vi đầu tiên** là một ứng dụng chỉ đọc, một phiên bản driver và một danh sách truy vấn có thể kiểm chứng. Chỉ tuyên bố hỗ trợ ứng dụng khi driver đọc đúng tên cột, kiểu, giá trị, lỗi và trạng thái phiên cho các ca đã chốt.

## Bắt đầu từ đâu?

| Nhu cầu | Tài liệu |
|---|---|
| Nắm tiến độ, việc đang chặn, người cần phối hợp | [Bảng điều phối](docs/status.md) |
| Quyết định có đầu tư hay không | [Tính khả thi và các phương án](docs/decisions/0001-gateway.md) |
| Đọc luồng xử lý, giới hạn và cây thư mục | [Kiến trúc hệ thống](docs/architecture.md) |
| Lập lịch, giao việc và nghiệm thu | [Lịch G0–G3](docs/plan.md), [G4](docs/g4.md), [G5](docs/g5.md), [G6](docs/g6.md), [G7](docs/g7.md), [G8](docs/g8.md), [G8.1](docs/g8.1.md) và [G9](docs/g9.md) |
| Thay đổi dữ liệu đi qua các module | [Hợp đồng tích hợp](docs/contracts.md) |
| Xác định thế nào là đúng | [Bộ ca và bằng chứng](docs/acceptance.md) |
| Tiếp nhận công việc từ người hoặc phiên khác | [Quy ước phối hợp](docs/coordination.md) |

## Chạy lại hồi quy trong lab

Gateway là binary Rust cho Linux. Chỉ bộ thử dùng .NET. Đã kiểm tra với Rust 1.95.0, .NET SDK 10.0.405, Microsoft.Data.SqlClient 6.1.8 và PostgreSQL 17.12. Cần Python 3.10+, OpenSSL, pkg-config, header OpenSSL, trình biên dịch C và Docker cục bộ qua socket `/var/run/docker.sock`.

Trong máy cloud đã chuẩn bị, mở Bash ở thư mục gốc repo và nạp hai bộ công cụ cài theo người dùng. Trên máy đã có Rust và .NET trong PATH, bỏ qua hai lệnh này.

```bash
source /workspace/rust-env.sh
source /workspace/dotnet-env.sh
```

Cần image `postgres:17-bookworm` có sẵn. Nếu thiếu, chạy `docker --host=unix:///var/run/docker.sock pull postgres:17-bookworm`. Sau đó kiểm tra từ thư mục gốc repo.

```bash
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --locked
python3 -m unittest discover -s tests
bash .agents/skills/posql-db/scripts/check.sh pg
python3 tests/smoke.py
python3 tests/g4.py
python3 tests/g6_pg.py
python3 tests/g7_pg.py
python3 tests/g7_lab.py --quick
python3 tests/g8_lab.py --quick
python3 tests/load.py > /tmp/posql-load.json
```

Bộ thử build gateway và client theo lockfile, tạo PostgreSQL dùng một lần, tài khoản chỉ đọc, chứng chỉ thử và mật khẩu ngẫu nhiên. Các cổng thử đều do hệ điều hành chọn trên loopback. `smoke.py` chạy 16 ca qua SqlClient, diễn tập quay lui giữa hai cấu hình, kiểm tra hủy lệnh và timeout khi chờ khóa, đổi dữ liệu và kiểu cột qua kết nối quản trị riêng rồi dừng PostgreSQL có chủ đích. Chờ `PASS PoSQL end-to-end` và mã thoát 0.

`load.py` chạy LOAD-01 trên Linux bằng bản Release, xen kẽ truy vấn 1 và 256 hàng ở 1, 5 và 10 phiên. Kết quả JSON ghi ra stdout, tiến độ và `PASS LOAD-01` ghi ra stderr. Chạy riêng khi máy ít tải. Xem [hồ sơ G3 và SQL tham chiếu](docs/acceptance.md) hoặc [kết quả đo G4](docs/g4/results.md). Không cần SQL Server. Không lưu chứng chỉ hay mật khẩu trong repo.

`tests/g4.py` tạo PostgreSQL có TLS và hai gateway trên loopback. Bộ thử thay chứng chỉ, kiểm tra quyền, giới hạn phiên, hủy lệnh, ngừng nhận kết nối và quay lui. Chỉ dùng PostgreSQL tạm do script tự tạo. Ca Rust `postgres_stalled_tls` cần PG có khóa đồng bộ nên Cargo đánh dấu `ignored` trong lượt unit test. Script `tests/g4.py` tự chạy riêng ca này, kiểm tra cả ATTENTION và ngắt kết nối. Từ G6, script gọi thêm `postgres_stalled_page`. Cần thấy hai dòng `PASS CAN-04`, hai dòng `PASS CAN-06` và dòng `PASS G4` cuối cùng. `tests/g6_pg.py` chạy ca riêng `pagination::postgres_pages` trên PostgreSQL tạm có TLS. `tests/load.py --full` đo 3 lượt tại mỗi mức tải, cần ít nhất 108 phút. Chặng PG trong bài tải G3 dùng lab cục bộ.

Xem [hướng dẫn build image và CI](deploy/README.md) để chạy `deploy/check-image.py` và `tests/g4_image.py` với image vừa build. [Vận hành G4](docs/g4/operations.md) mô tả hồ sơ TLS, theo dõi và cách chạy lại tác vụ tổng hợp độc lập.

## Chạy G8

`tests/g8_lab.py --quick` kiểm tra nhận kết nối, sức chứa và SortKey qua hai hồ sơ trong lab. [Hướng dẫn G8](docs/g8/benchmark.md) tách kiểm thử nhanh khỏi so sánh 207 đường. [Bộ một triệu đơn](docs/g8/plans.md) cần checkout G7 riêng và PG 17.12 tạm. Giữ nguyên địa chỉ loopback, tách CA và role của lab khỏi mọi hệ thống phục vụ người dùng.

## Chạy G7

`tests/g7_lab.py --quick` dùng gateway và SqlClient Debug đã build bởi `tests/g4.py`. Script khởi tạo PostgreSQL tạm, kiểm tra cấu hình mặc định trước khi tạo Orders, sau đó dùng `sales-v2` để thử [mẫu S/J/K](docs/g7/workload.md) và 24 ca từ chối. `tests/g7_pg.py` kiểm riêng quyền, thay bảng, kiểu và EXPLAIN.

[Bộ đầy đủ](docs/g7/benchmark.md) có thêm kiểm tra hủy, quay lui G6 và đo tải nối tiếp. Chỉ giữ ứng viên khi đạt đủ [12 tiêu chí](docs/g7/acceptance.md). Xem [bàn giao bốn luồng](docs/status.md) và [kết quả](docs/g7/results.md). Chưa kết nối hệ thống staging.

## Chạy G6

Làm theo [hướng dẫn tái hiện](docs/g6/benchmark.md) để ghim G5 và G6 ở hai checkout. Từ [kế hoạch](docs/g6.md), tra cứu [bàn giao từng luồng](docs/status.md). `tests/g6_lab.py` kiểm tra phân trang, quyền, thay đổi dữ liệu, lỗi giữa trang và quay lui. `tests/g6_load.py` có hai phép đo dài, gồm 27 đường trên truy vấn G5 và 24 đường trên lượt duyệt 2.501 hàng. Chạy lần lượt sau khi hai vị trí đo cùng G5 đạt độ ổn định. Không dùng kết quả CI nhanh thay thế.

## Chạy G5

Dùng hai checkout và cùng một client Release theo [hướng dẫn G5](docs/g5/benchmark.md). Bộ hồi quy thêm `tests/g5_lab.py` để đo từng công đoạn, kiểm tra dữ liệu và diễn tập quay lui bằng hai binary. `tests/g5_load.py` chạy đối chứng, phân tích 1–1.000 hàng và hồ sơ dài 27 đường, tối thiểu 162 phút. Theo dõi `progress.json` và `trials.jsonl` trong thư mục đầu ra. Phiên bản G4 cố định tại `753cbb1`.

Hai lệnh sau dùng riêng để đo compiler và bộ ghi trong bộ nhớ. Không chạy song song với bài đo tải.

```bash
cargo test --release --locked -p posql-compiler --lib tests::measure_compile -- --ignored --exact --nocapture
cargo run --release --locked -p posql-tds --example response_bench
```

## Khởi chạy thủ công trong lab

Để giữ gateway chạy cho client riêng, chuẩn bị PostgreSQL cục bộ với bảng `public.customers(customer_id integer PRIMARY KEY, customer_name varchar(50) NULL, sort_key integer NULL)`. Cấp SELECT cho role riêng. Thiết lập các biến bên dưới bằng cấu hình cục bộ an toàn rồi chạy `cargo run --locked -p posql-server`. Không dùng thông tin đăng nhập production.

| Biến | Mục đích |
|---|---|
| `POSQL_USER`, `POSQL_PASSWORD` | Tài khoản SQL thử nghiệm tại gateway, độc lập với PG |
| `POSQL_PFX`, `POSQL_PFX_PASSWORD` | Tệp PKCS#12 và mật khẩu. Chứng chỉ phải khớp tên/IP máy chủ và được client tin cậy |
| `POSQL_PROFILE` | Để trống khi chạy thường. Đặt `1` chỉ khi chẩn đoán trong lab, ghi thời lượng và số đếm vào stderr |
| `POSQL_PORT` | Mặc định 1433, địa chỉ mặc định 127.0.0.1 |
| `PGDATABASE`, `PGUSER`, `PGPASSWORD`, `PGPORT` | PG cục bộ 127.0.0.1. Cổng mặc định 5432. Chặng PG của chế độ lab dùng loopback không TLS |
| `POSQL_SQL_PROFILE` | Mặc định `customers-v1`. Chọn `sales-v2` để bật các mẫu G7 và kiểm cả [hai bảng](docs/g7/workload.md) khi gọi `/ready`. Giá trị rỗng hoặc lạ chặn khởi động |
| `POSQL_MODE`, `POSQL_BIND` | Mặc định `lab` và loopback. Chỉ được mở ngoài loopback trong chế độ `staging` với TLS tới PG |
| `PGHOST`, `POSQL_PG_CA` | Bắt buộc ở chế độ staging. Tên hoặc IP phải khớp chứng chỉ, tệp PEM chứa CA tin cậy |
| `POSQL_MAX_SESSIONS`, `POSQL_DRAIN_SECONDS` | 1–16 phiên và 1–300 giây chờ khi dừng. Mặc định 16 và 10 |
| `POSQL_MAX_PREAUTH`, `POSQL_MAX_PREAUTH_PER_IP` | Mặc định 32 kết nối đang bắt tay và tối đa 16 mỗi IP. [Miền cấu hình](docs/g8/admission.md) |
| `POSQL_PRELOGIN_SECONDS` | Mặc định 3 giây cho PRELOGIN, trong tổng 10 giây đến hết LOGINACK |
| `POSQL_LOGIN_FAILURE_LIMIT`, `POSQL_LOGIN_COOLDOWN_SECONDS` | Mặc định 5 lỗi xác thực trong cửa sổ 60 giây thì tạm dừng nhận IP đó 30 giây |
| `POSQL_HEALTH_PORT` | Không đặt thì tắt. Nếu bật, chỉ nghe HTTP trên loopback, phục vụ `/live`, `/ready` và `/metrics` |

Có thể dùng hậu tố `_FILE` cho ba biến mật khẩu để đọc từ tệp. Chỉ chọn một cách cấp cho mỗi biến.

Client dùng database logic `Sales`, TLS 1.2, `Encrypt=True`, `TrustServerCertificate=False`, `Pooling=False` và `MultipleActiveResultSets=False`. Ví dụ T-SQL dùng tham số `@minId` khai báo `SqlDbType.Int` trong `SqlCommand`.

```sql
SELECT TOP (2) [Id], [Name] FROM [dbo].[Customers]
WHERE [Id] > @minId ORDER BY [Id] ASC;
```

## Giới hạn của bản thử

- Mỗi yêu cầu chứa một lệnh thuộc tập cho phép. SQLBatch và RPC `sp_executesql` nhận truy vấn đọc với tham số int, gồm NULL. [Customers](docs/g4/workload.md) hỗ trợ khoảng và kiểm tra NULL. Riêng `sales-v2` nhận `@@VERSION`, `DB_NAME()`, `SET NOCOUNT ON|OFF` qua SQLBatch và [mẫu JOIN cố định](docs/g7/workload.md) với COUNT hoặc ISNULL trên đúng cột đã định.
- Chưa hỗ trợ ghi, DDL, JOIN tùy ý, SET khác, MARS, pooling, transaction do client điều khiển hay stored procedure nghiệp vụ. Mỗi trang là một giao dịch đọc riêng. Kết quả đếm có thể khác số đơn đọc được nếu dữ liệu thay đổi giữa các yêu cầu.
- Tối đa 16 phiên, một kết nối PG mỗi phiên, tối đa 8 KiB văn bản SQL UTF-8, 256 token ngoài khoảng trắng, 32 tham số và 32 cột. PostgreSQL có timeout 5 giây mỗi statement. Gateway truyền từng hàng qua kênh tối đa 8 hàng, gói TDS tối đa 4.096 byte. Ngân sách cộng dồn cho mỗi kết quả là 1.000 hàng và 1 MiB dữ liệu hàng ước tính.
- Khi hủy lệnh hoặc có lỗi backend, bỏ mọi hàng đã nhận của lệnh đó và kết nối lại. Chỉ dùng kết quả sau khi đọc đến hết và xác nhận thành công. Luồng khác vẫn chạy độc lập.
- Đã thử hủy khi chờ khóa PostgreSQL, đọc chậm và đo tải trên dữ liệu tổng hợp. Chưa đối chiếu với SQL Server, chưa kiểm thử ứng dụng thật hay chứng minh SLA. Xem [bảng điều phối](docs/status.md) khi tiếp quản.
