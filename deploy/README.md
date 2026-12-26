# Đóng gói PoSQL và kiểm tra CI

Các lệnh chạy từ gốc repo trên Linux với Docker BuildKit. Bộ kiểm tra dùng socket Docker cục bộ `/var/run/docker.sock`. Mọi thao tác ở đây chỉ tạo ảnh cục bộ hoặc container dùng một lần. Chưa cấp lưu lượng ứng dụng.

## Hồ sơ đọc qua catalog

Đặt `POSQL_SQL_PROFILE=catalog-v1` và `POSQL_CATALOG_FILE=/run/posql/catalog.toml` trên gateway. Gắn [TOML đã duyệt](../crates/posql-catalog/src/lab.toml) chỉ đọc ở đúng đường dẫn cho UID 65532, không đặt bí mật trong tệp. Image không chứa catalog triển khai hoặc trình chạy client. Đối chiếu [điều kiện khởi động, quyền PG và cấu trúc mẫu](../docs/g9/runbook.md) trước khi bật. Để giữ hồ sơ cũ, không truyền biến đường dẫn này. Kiểm `/ready` sau mỗi lần khởi động. Format 1 của G9.1 không hỗ trợ nạp lại trong tiến trình.

[G9.2](../docs/g9.2/runbook.md) dùng [TOML format 2](../crates/posql-catalog/src/lab-v2.toml) với cùng tên hồ sơ. So bằng chuỗi phân biệt hoa thường và dấu, chỉ bỏ U+0020 ở cuối. Xác minh quy tắc này với ứng dụng trước khi bật. Nếu cần SIGHUP trên Unix, bật `POSQL_CATALOG_RELOAD=1` và gắn cả thư mục catalog chỉ đọc. Thay tệp nguyên tử từ phía máy chủ. Xác nhận epoch, readiness và mở kết nối mới cho phiên đã rút. Không dùng reload thay cho thu hồi quyền khẩn cấp.

## Build từ mã nguồn

Dùng checkout sạch khi gắn mã commit. Dockerfile ghim Rust 1.95.0 theo digest, dùng Cargo.lock và chỉ sao chép binary, trình nạp, thư viện động cần thiết và cấu hình DNS vào ảnh `scratch`. Ảnh chạy với UID và GID 65532, cổng TDS 1433 và nhận SIGTERM trực tiếp. `.dockerignore` chỉ cho phép mã Rust, manifest, lockfile và script chuẩn bị thư mục runtime.

```bash
rev=$(git rev-parse HEAD)
docker build --build-arg REVISION="$rev" -t "posql:$rev" .
python3 deploy/check-image.py "posql:$rev" --revision "$rev"
python3 tests/g4_image.py "posql:$rev"
python3 tests/g4_image.py "posql:$rev" --sales
```

Nếu mạng build dùng CA nội bộ, truyền bundle CA công khai qua BuildKit. Ví dụ trên máy cloud dùng `docker build --secret id=cargo_ca,src=/etc/ssl/certs/ca-certificates.crt -t posql:local .`. Cargo vẫn xác minh TLS. Bundle chỉ được gắn tạm trong bước build. Chứng chỉ PostgreSQL được cấp riêng khi chạy.

## Đóng gói ngoại tuyến

Dùng máy Linux tin cậy, đã có Rust và cache phụ thuộc. Thay thế bước biên dịch trong Docker bằng ngữ cảnh BuildKit cục bộ từ bản Release cùng các thư viện của máy build. Kiểm tra trên cùng kiến trúc CPU. Phiên bản thư viện có thể khác ảnh build trong Docker. Không dùng kết quả này để xác nhận hai ảnh giống nhau.

```bash
cargo build --offline --locked --release --bin posql-server
sh deploy/build-local.sh posql:local
python3 deploy/check-image.py posql:local
```

`check-image.py` cần Python 3.10+, OpenSSL và tệp `tests/smoke.py`. Script kiểm tra người dùng, cổng, entrypoint, biến môi trường và nhãn revision nếu yêu cầu. Tạo chứng chỉ và các tệp mật khẩu tạm, chạy với `--network none --read-only --cap-drop ALL --security-opt no-new-privileges`. Xác nhận thiếu CA của PG bị từ chối, có CA thì mở được listener, SIGTERM dừng sạch. Dùng `tests/g4_image.py` với Docker, .NET SDK 10, OpenSSL và image PostgreSQL cục bộ để chạy [Customers](../docs/g4/workload.md) qua image. Script kiểm tra cả chặng TDS và trạng thái TLS của phiên PG bằng `pg_stat_ssl`. Bộ `tests/g4.py` kiểm tra đường hủy, thay chứng chỉ, quyền và lỗi xác minh trên binary riêng.

## G8 · Giới hạn tiếp nhận trong lab

Mỗi tiến trình giới hạn riêng số kết nối đang bắt tay và số phiên sau xác thực. Đọc [bảng tham số và số liệu](../docs/g8/admission.md) trước khi thay cấu hình. Với mặc định, dự trù tối đa 32 kết nối bắt tay và 16 phiên, cộng phần listener, HTTP giám sát, socket vừa nhận, kết nối PG của từng phiên, một probe riêng và đường hủy. Đặt `POSQL_MAX_PREAUTH_PER_IP` theo số client dùng chung địa chỉ. Nhiều client sau NAT chịu chung thời gian tạm dừng khi sai đăng nhập. Không dùng các giá trị lab để thay ngưỡng cần duyệt ở Q-04.

- `/ready` trả 503 khi đang rút phiên, khi một trong hai ngân sách toàn cục đầy hoặc khi probe PG không thành công. Hết chỗ riêng của một IP vẫn cho phép kiểm tra sẵn sàng chung.
- `posql_sessions_active` đếm từ lúc xác thực hợp lệ và được cấp chỗ, gồm cả bước kết nối PG. Dùng thêm `posql_preauth_active`. Kiểm riêng số lần từ chối theo nguyên nhân và số lần hết hạn. Hai số đếm không dùng chung đơn vị với số tác vụ song song trong PG.
- [G8.1 sau review](../docs/g8.1/operations.md#đọc-số-liệu-sau-review) tách `posql_login_cooldown_rejected_total` khỏi `posql_login_failures_total`. Số lỗi đăng nhập vẫn bao gồm lỗi mở PG. Theo dõi `posql_session_io_errors_total` khi điều tra phiên mất kết nối, hết hạn đọc hoặc lỗi ghi. Đối chiếu với bộ đếm theo giai đoạn, tránh cộng nhiều lần cùng một sự cố.
- Khi quay lại G7, khôi phục cả binary, cấu hình và cách đọc số liệu cũ. Làm theo [BACK-08](../docs/g8/acceptance.md) trên loopback. Không tự phát lại trang chưa đóng xong.

## Trước khi thử trên staging

1. Vận hành điền [phiếu đầu vào](../docs/g4/inputs.md) và thay các giá trị mẫu trong `deploy/staging.env.example` ngoài Git. Đặt trần phiên theo ngân sách đã duyệt, tính thêm truy vấn readiness, kết nối hủy và thời gian chạy song song hai bản.
2. Gắn riêng thư mục bí mật chỉ đọc vào `/run/posql`. Cấp quyền đọc cho UID 65532, chỉ cho phép đúng các tệp đã liệt kê. Không gắn khóa CA riêng. Dùng PKCS#12 đúng hostname TDS và bundle PEM của PostgreSQL đúng môi trường. Mỗi mật khẩu chỉ nhận từ một nguồn. Đừng đặt giá trị mật khẩu thật trong tệp mẫu hay build argument.
3. Giữ loopback khi client dùng chung không gian mạng. Để client khác truy cập, cần cấu hình địa chỉ IPv4 trên mạng riêng của container và giới hạn nguồn TCP bằng chính sách mạng. Không công khai cổng trên Internet. Bật filesystem chỉ đọc, bỏ Linux capabilities và cấm nâng đặc quyền.
4. Kiểm tra HTTP từ tiến trình giám sát dùng chung không gian mạng. Ảnh không có shell hoặc curl. `/live` xác nhận tiến trình hoạt động, `/ready` yêu cầu còn chỗ và PG đạt kiểm tra, `/metrics` trả số liệu. Cổng HTTP chỉ nghe loopback. Khi thay chứng chỉ, khởi động bản mới với tệp mới, xác nhận TLS và readiness, rút bản cũ khỏi tuyến trước khi gửi SIGTERM. Thời gian chờ của trình quản lý phải lớn hơn `POSQL_DRAIN_SECONDS`.
5. Ghi lại SHA mã, ID ảnh cục bộ, digest từ registry nếu sau này phát hành, báo cáo kiểm tra theo chính sách tổ chức và kết quả [BACK-04](../docs/g4/acceptance.md). ID cục bộ khác với digest manifest phát hành. Vẫn phải duyệt ảnh và diễn tập quay lui trước khi cho thí điểm.

## GitHub Actions

`.github/workflows/gateway.yml` chỉ yêu cầu quyền đọc mã. Khi mở PR hoặc push lên main, CI kiểm tra Rust, client .NET, PostgreSQL tạm, các ca G4 trong lab, ảnh và một job đo LOAD-01 riêng. Job tải lưu `load.json` 14 ngày. Driver dùng .NET SDK 10.0.405, PostgreSQL 17 được ghim theo digest. Cập nhật các digest cùng đợt rà soát phụ thuộc.

Chạy thủ công workflow để đo `--full` hoặc đặt biến repo `POSQL_WEEKLY_LOAD=true` để bật đo hằng tuần vào 02:23 UTC Chủ nhật. Mỗi lần đo dài cần ít nhất 108 phút, chưa tính build. Lịch mặc định không khởi chạy các job nếu chưa bật biến. CI không phát hành ảnh, không dùng bí mật staging và không tải SQL Server. Job image xác minh cấu hình, khởi động, đọc dữ liệu qua SqlClient và TLS tới PG. Việc duyệt bản phát hành theo chính sách nội bộ và đo LOAD-04 trên staging còn chờ vận hành.

## Kiểm tra riêng G7

`tests/g4_image.py` giữ cấu hình mặc định và chỉ cần Customers. Khi dùng `--sales`, script thêm [dữ liệu F](../docs/g7/workload.md) vào PostgreSQL tạm, bật `POSQL_SQL_PROFILE=sales-v2` cho image rồi kiểm đếm và phân trang qua SqlClient. Kiểm tra cả hai biến thể trên cùng image. Không cần thay đổi image hay tệp mật khẩu. Để rút bản G7, dừng lệnh S/J/K ở client và làm theo [BACK-07](../docs/g7/acceptance.md).
