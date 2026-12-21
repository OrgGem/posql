# G4 · Vận hành gateway chỉ đọc

Dùng [hướng dẫn đóng gói](../../deploy/README.md) để tạo image và xem `deploy/staging.env.example` để chuẩn bị cấu hình. Các ví dụ bên dưới áp dụng cho mạng cô lập và bộ [Customers](workload.md). Giá trị và ngưỡng thật phải lấy từ [Q-01, Q-03 và Q-04](inputs.md).

## Phân biệt hai chế độ

| Mục | `lab` mặc định | `staging` |
|---|---|---|
| Địa chỉ nghe TDS | IPv4 loopback | IPv4 cấu hình bằng `POSQL_BIND`. Mặc định 127.0.0.1 |
| Kết nối PostgreSQL | Chỉ 127.0.0.1, không TLS, không đặt CA | Bắt buộc `PGHOST` và tệp PEM `POSQL_PG_CA`. Phải xác minh tên hoặc IP, chỉ tin các CA được cấp |
| Hủy truy vấn | Dùng kết nối PG riêng đến cùng endpoint | Kết nối hủy dùng cùng chính sách TLS 1.2 trở lên. Nếu xác minh thất bại, không thử lại bằng kết nối rõ |
| Client | TDS 7.4 qua TLS 1.2 | Cùng giao thức và xác minh chứng chỉ. Không bật trust-all, MARS hoặc pooling |

Bật `POSQL_MODE=staging` trên máy lab chỉ chọn chính sách kết nối an toàn hơn. Bằng chứng triển khai staging đòi hỏi bộ dữ liệu và hạ tầng được duyệt. Tường lửa, quyền truy cập mạng, theo dõi và luân chuyển bí mật do đơn vị vận hành quản lý.

## Trước khi mở phiên thử

1. Xác nhận đúng commit, digest image và mapping. Chạy container không đặc quyền, filesystem chỉ đọc, bỏ capabilities, giới hạn tài nguyên và lưu lượng đến. Không bật địa chỉ nghe công khai trên Internet.
2. Chuẩn bị `POSQL_PFX` là PKCS#12 cho TDS và `POSQL_PG_CA` là PEM công khai của CA cho PG. Tên trong chứng chỉ phải khớp endpoint tương ứng. Đặt `POSQL_PASSWORD_FILE`, `PGPASSWORD_FILE`, `POSQL_PFX_PASSWORD_FILE` vào ba tệp bí mật riêng chỉ đọc. Không đặt đồng thời biến giá trị trực tiếp. Không lưu khóa CA, chuỗi kết nối hay mật khẩu trong repo, log và image.
3. Giới hạn tên và mật khẩu đăng nhập TDS ở 128 đơn vị mã UTF-16 mỗi trường. Đặt `POSQL_USER`, `PGUSER`, `PGDATABASE`, `PGHOST`, `PGPORT`, `POSQL_PORT`, `POSQL_MAX_SESSIONS` và `POSQL_DRAIN_SECONDS`. Đặt `POSQL_HEALTH_PORT` nếu cần giám sát. Giá trị 0 của cổng TDS và HTTP chọn cổng ngẫu nhiên trong lab. Cần endpoint cố định cho bộ điều phối.
4. Dành ngân sách cho cả instance cũ, mới và các đường hủy, probe. Trần 1–16 tính cả phiên đang bắt tay. Khi đầy, gateway đóng TCP mới trước đăng nhập, không xếp hàng vô hạn. Các phiên hiện tại giữ kết nối PG riêng.
5. Dùng vai trò chỉ đọc, schema như [hợp đồng](../contracts.md), kiểm tra người dùng, quyền và chính sách RLS bên ngoài gateway. `/ready` kiểm tra role và mapping trong giao dịch đọc. Gateway cũng kiểm tra lại trước mỗi truy vấn bảng. Kiểm tra này không bao quát mọi quyền trên toàn cluster.

## Kiểm tra và theo dõi

HTTP chỉ nghe 127.0.0.1 trong cùng không gian mạng. Dùng tiến trình giám sát ngoài image. Không xuất bản cổng này ra ngoài.

| Đường dẫn | Hành vi | Cách xử lý |
|---|---|---|
| `GET /live` | 200 khi tiến trình xử lý được yêu cầu, gồm lúc rút phiên | Chỉ dùng cho kiểm tra tiến trình |
| `GET /ready` | 200 khi còn chỗ, chưa rút phiên, PG đăng nhập được, role và mapping hợp lệ, SELECT 1 thành công. Hạn 3 giây | 503 khi một điều kiện không đạt hoặc probe trước chưa xong. Ngừng cấp phiên mới từ bộ điều phối, kiểm tra PG và trần phiên |
| `GET /metrics` | Prometheus text, bộ đếm và histogram trong vòng đời tiến trình | Thu thập theo instance. Không dùng mã khách hàng hay câu SQL làm nhãn |

`/ready` chỉ thông báo trạng thái. Khi PG hỏng, phía điều phối phải ngừng chuyển lưu lượng mới. Tiến trình có thể vẫn nghe TDS để báo lỗi đăng nhập backend. Mỗi lần probe dùng tối đa một kết nối bổ sung có `application_name=posql-probe`. Không gửi đồng thời nhiều probe tới cùng instance.

- `posql_sessions_active`, `posql_max_sessions`, `posql_sessions_rejected_total` và `posql_draining` cho biết sức chứa và trạng thái dừng.
- `posql_queries_started_total` đếm các plan hợp lệ đã chuyển sang luồng thực thi. `posql_queries_rejected_total` đếm yêu cầu bị từ chối trước bước đó. `posql_queries_failed_total` đếm lỗi sau khi bắt đầu hoặc đóng khi ghi bị ngắt. `posql_rows_total` chỉ cộng số hàng của kết quả thành công. `posql_login_failures_total` ghi từ chối đăng nhập TDS hoặc lỗi mở PG.
- `posql_cancellations_total` đếm lần yêu cầu hủy PG, gồm hủy chủ động, ngắt kết nối, lỗi hoặc timeout. `posql_cancel_send_failures_total` đếm lần gửi không thành công. Hai số này không xác nhận backend đã dừng.
- `posql_query_duration_seconds` đo từ lúc đã nhận gói yêu cầu đến hết xử lý plan gồm ghi phản hồi. `posql_time_to_first_row_seconds` tính từ lúc bắt đầu thực thi tới khi đẩy hàng đầu, không ghi mẫu với tập rỗng. Độ trễ quan sát bởi ứng dụng phải đo tại client.

Ví dụ PromQL theo dõi p95 toàn gateway và số lần gửi hủy thất bại trong 5 phút. Đặt cảnh báo thực tế theo Q-04 và quan sát cả số mẫu.

```promql
histogram_quantile(0.95, sum by (le) (rate(posql_query_duration_seconds_bucket[5m])))
sum(increase(posql_cancel_send_failures_total[5m]))
```

## Chạy lại trên fixture riêng

Lệnh dưới chỉ dùng trên endpoint dành riêng cho đúng ba hàng Customers và chứng chỉ đã được tin cậy. Đặt `POSQL_HOST`, `POSQL_PORT`, `POSQL_USER`, `POSQL_PASSWORD` trong môi trường client được cấp quyền. Client Linux có thể dùng `SSL_CERT_FILE` trỏ tới CA đúng. Chế độ replay chỉ đọc, không đổi schema hay chạy ca từ chối.

```bash
dotnet restore --locked-mode tests/clients/dotnet
dotnet build --no-restore -c Release tests/clients/dotnet
dotnet tests/clients/dotnet/bin/Release/net10.0/PoSQL.Smoke.dll replay customers-v1
```

Không sử dụng `smoke.py`, `g4.py`, `g4_image.py` hoặc `load.py` để điều khiển hạ tầng đang phục vụ. Các script này tự tạo container và chứng chỉ tạm. Chúng có thể thay quyền, thay schema hoặc dừng server của chính bộ thử.

## Khi hủy, mất PG hoặc thay phiên bản

Khi gặp lỗi 50002 hoặc hủy, bỏ mọi hàng của lệnh và mở lại kết nối khi đường truy cập đã sẵn sàng. Nếu `pg_cancel_sent=false`, kiểm tra endpoint, CA, hostname và trạng thái TLS của PG. Đối chiếu số lệnh chờ và số phiên với PostgreSQL trước khi tiếp tục. Ngay cả khi đã có ACK, lệnh bị chặn có thể còn tồn tại tới `statement_timeout` 5 giây hoặc lâu hơn nếu backend mất phản hồi.

Để thay chứng chỉ hoặc image, mở bản mới bằng tệp mới, xác nhận readiness và đọc lại fixture, sau đó rút bản cũ khỏi tuyến. SIGTERM làm đóng listener TDS, `/ready` báo 503 và phiên cũ tiếp tục tới khi tự đóng hoặc hết `POSQL_DRAIN_SECONDS`. Hết hạn, tác vụ phiên còn lại bị dừng. Đặt thời gian chờ của trình quản lý dài hơn hạn này. Khi cần quay lui, thực hiện [BACK-04](acceptance.md) và giữ lại bằng chứng theo [quy ước](../coordination.md).
