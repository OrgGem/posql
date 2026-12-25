# G8 · Giới hạn kết nối trước đăng nhập

**CHG-006 · [Kiểm tra tiếp nhận đã đạt](results.md) trên `b5d0933`.** [Rà soát G7](../g7/review.md) xác nhận [vòng nhận TCP](../../crates/posql-server/src/main.rs) ở `f31d5a7` giữ một chỗ trong `POSQL_MAX_SESSIONS` ngay từ khi nhận socket. PostgreSQL chỉ mở sau xác thực. G8 tách chi phí bắt tay khỏi số phiên được phép dùng PostgreSQL. Các giá trị dưới đây dành cho lab. [G8](../g8.md) và [ma trận nghiệm thu](acceptance.md) quy định cách xét bản ghép.

## ADM-08 · Hai giới hạn trên mỗi tiến trình

Gọi P là trần trước xác thực, S là trần phiên, I là trần trước xác thực của một IP. Đọc một lần trong [Settings](../../crates/posql-server/src/config.rs) trước khi mở bất kỳ listener nào. Dùng mặc định khi thiếu biến. Từ chối giá trị rỗng, không phải số nguyên thập phân, tràn số hoặc ngoài miền. Lỗi cấu hình chỉ nêu tên biến. Áp dụng cho cả hai hồ sơ SQL.

| Biến | Mặc định | Miền | Ý nghĩa |
|---|---:|---:|---|
| `POSQL_MAX_PREAUTH` | 32 | 1–128 | P, gồm cả thời gian trả lỗi trước khi chuyển sang S |
| `POSQL_MAX_PREAUTH_PER_IP` | min(16, P) | 1–P | I, kiểm tra sau khi đọc P |
| `POSQL_PRELOGIN_SECONDS` | 3 | 1–9 | Hạn nhận đủ và kiểm tra PRELOGIN đầu tiên |
| `POSQL_MAX_SESSIONS` | 16 | 1–16 | Giữ miền cũ của S, đổi thời điểm lấy chỗ |
| `POSQL_LOGIN_FAILURE_LIMIT` | 5 | 1–100 | Ngưỡng từ chối đăng nhập trong cửa sổ 60 giây của một IP |
| `POSQL_LOGIN_COOLDOWN_SECONDS` | 30 | 1–300 | Khoảng tạm ngừng nhận kết nối mới của IP đó |
| `POSQL_DRAIN_SECONDS` | 10 | 1–300 | Giữ hạn rút phiên khi dừng |

**Hạn tuyệt đối.** Lấy `t0` theo đồng hồ đơn điệu ngay khi `accept` trả về. Dùng cùng `t0` cho hai hạn. Tách phần `receive`, kiểm loại `0x12` và `check_prelogin` trong [transport.rs](../../crates/posql-tds/src/transport.rs) khỏi phần gửi phản hồi và bắt tay TLS. Đến hạn đầu mà chưa kiểm xong toàn bộ thông điệp qua EOM thì đóng. Gói đầu hoặc từng mảnh đến đúng giờ không gia hạn. Phản hồi tùy chọn `0x04`, bắt tay TLS 1.2 bọc `0x12`, LOGIN7, mở PG và ghi xong LOGINACK đều phải hoàn tất trước `t0 + 10 giây`. Giữ giới hạn gói 4.096 byte, 256 mảnh, thông điệp 128 KiB và dữ liệu bắt tay TLS vào 64 KiB. Giữ hạn 5 giây của [Session::connect](../../crates/posql-postgres/src/lib.rs) trong thời gian còn lại. Kể cả khi tác vụ bắt đầu muộn, kiểm lại hạn trước khi chuyển chỗ và mở PG.

| Bước | Chỗ đang giữ | Quyết định |
|---|---|---|
| Nhận TCP | Chưa có | Kiểm trạng thái dừng, P, thời gian tạm ngừng của IP rồi I. Nếu bị chặn, đóng socket ngay, không tạo tác vụ, không gửi token. Nếu nhận, giữ đồng thời một chỗ P và một lượt của IP trước khi tạo tác vụ |
| PRELOGIN và TLS | P, I | Gói sai, lỗi TLS, hết hạn hoặc mất kết nối thì đóng. Không mở PG. Giữ kiểm tra mã hóa bắt buộc và MARS tắt |
| LOGIN7 sau TLS | P, I | Nhận trọn thông điệp. Sai loại hoặc bị [Login](../../crates/posql-tds/src/lib.rs) từ chối thì trả 18456 rồi đóng khi còn ghi an toàn. Bỏ vùng nhớ đăng nhập sau khi xác thực |
| LOGIN7 hợp lệ | P, I → S | Kiểm lại hạn và trạng thái dừng. Lấy ngay một chỗ S và trả P cùng lượt IP trong một lần đổi trạng thái. Nếu S đầy, giữ P và I đến khi gửi 50002 rồi đóng. Không xếp hàng đợi S, không gọi PG |
| Mở PG và ghi LOGINACK | S | Chỉ gọi `Session::connect` sau khi có S. Lỗi PG trả 50002 rồi đóng nếu còn thời gian. Chỉ vào `requests` khi LOGINACK đã ghi xong |
| Xử lý và kết thúc | S | Giữ S suốt vòng lệnh, kể cả lúc chờ, hủy và dọn đối tượng Session. Trả S đúng một lần khi kết thúc. Giữ NOCOUNT riêng, quy tắc 50001, 50002 và ATTENTION của G7 |

18456 giữ state 1, class 14. 50002 giữ state 1, class 16. Dùng [phản hồi lỗi hiện hành](../../crates/posql-tds/src/response.rs) với `rpc=false` trong đăng nhập. Không gửi LOGINACK cùng lỗi. Ghi dở, mất đồng bộ hoặc hết hạn thì đóng, không gửi nối thêm token. Không xét S trước khi xác thực, kể cả khi S đã đầy.

**Cách giữ giới hạn.** A thêm [admission.rs](../../crates/posql-server/src/admission.rs) trong `posql-server`. Dùng một vùng trạng thái chung cho các phép kiểm, đổi chỗ, bắt đầu dừng và lấy số liệu tức thời. Chỉ khóa khi cập nhật bộ đếm và bảng IP, thả khóa trước mọi I/O hoặc `.await`. Mỗi tác vụ sở hữu một đối tượng tự trả chỗ khi bị hủy hoặc thoát (`Drop`). Sau khi chuyển thành công, đối tượng chỉ còn giữ S. Kiểm cả nhánh lỗi tạo luồng, hết hạn, mất kết nối, hủy tác vụ và dừng cưỡng bức. Thu kết quả từng tác vụ trong `JoinSet` như hiện tại.

Tại mọi lần đổi trạng thái, số chỗ P bằng tổng lượt IP đang giữ, mỗi IP tối đa I và số chỗ S tối đa trần đã cấu hình. Tối đa P + S kết nối TDS đang được xử lý, mặc định 48, cộng tối đa một socket vừa nhận đang xét trong vòng lặp. Dự toán riêng hàng đợi TCP của hệ điều hành, bộ nhớ TLS, listener, HTTP nội bộ, tối đa S kết nối PG phục vụ phiên, một probe PG và dự phòng hủy theo [Q-04](../g4/inputs.md). C đo sự kết thúc thực ở PG vì `Session::drop` yêu cầu dừng tác vụ nền và PG có thể ghi nhận muộn hơn.

## PEER-08 · IP dùng chung và tạm dừng sau đăng nhập sai

Khóa theo địa chỉ IP của đầu TCP do listener trả về, bỏ cổng nguồn. Dùng `IpAddr::to_canonical` để IPv4 và dạng IPv4 ánh xạ trong IPv6 có cùng khóa. Kiểm cặp này bằng dữ liệu giả lập, giữ listener IPv4 hiện tại. Không đọc địa chỉ tự khai trong TDS hoặc tên máy. Cùng NAT hoặc proxy sẽ dùng chung I và lịch sử lỗi. Mỗi tiến trình giữ trạng thái riêng trong bộ nhớ. Không gộp theo tài khoản, không miễn trừ loopback. Đối chiếu số client đồng thời sau NAT, thời gian bắt tay và số bản sao với vận hành trước khi chốt [Q-01 và Q-04](../g4/inputs.md).

1. Phân biệt nội bộ LOGIN7 đúng cấu trúc nhưng bị từ chối xác thực hoặc sai database với thông điệp sai cấu trúc. Chỉ nhóm đầu tăng số lỗi của IP. Giữ so sánh thông tin đăng nhập và phản hồi 18456 chung. Lỗi TLS, sai khung, timeout, thiếu chỗ, lỗi PG, lỗi câu lệnh và ngắt kết nối không cộng vào ngưỡng.
2. Lỗi đầu tại `t` mở cửa sổ cố định `[t, t + 60 giây)`. Tới biên phải, bỏ số cũ trước khi xét sự kiện mới. LOGIN7 hợp lệ xóa số lỗi chưa đạt ngưỡng ngay cả khi S đầy. Lỗi chạm ngưỡng vẫn nhận 18456, xóa bộ đếm và đặt hạn tạm dừng tính từ lúc ra quyết định.
3. Trong thời gian tạm dừng, từ chối kết nối mới của IP đó. Các lượt đã nhận vẫn được xử lý trong hạn cũ. Chúng không rút ngắn hay kéo dài thời gian tạm dừng. Phiên S và IP khác tiếp tục hoạt động. Tới đúng hạn, IP có thể đăng nhập lại với cửa sổ mới.
4. Giới hạn bảng ở **1.024 IP** kể cả lịch sử. Xóa bản ghi rảnh không còn lịch sử. Kiểm hạn khi truy cập và quét dọn mỗi giây bằng một tác vụ chung. Khi thêm IP vào bảng đầy, thu hồi bản ghi rảnh đã hết hạn trước. Nếu vẫn đầy, chọn bản ghi rảnh chỉ đếm lỗi có hạn gần nhất, sau đó mới đến bản ghi rảnh đang tạm dừng có hạn gần nhất. Phá hòa theo thứ tự tạo. Đếm lần thu hồi sớm. Không thu hồi bản ghi có lượt P đang giữ. Luôn có bản ghi rảnh khi bảng đầy vì P tối đa 128. Không tạo hàng đợi, danh sách lịch sử hay bộ hẹn giờ riêng tăng theo số IP.

Thu hồi sớm có thể làm ngắn lịch sử lỗi hoặc thời gian tạm dừng của một IP khi bảng đầy. Giới hạn đồng thời P và I luôn có hiệu lực. D ghi nhận số lần thu hồi để đánh giá cùng vận hành. Chính sách này chỉ hỗ trợ kiểm soát tài nguyên của tiến trình. Tiếp tục giới hạn nguồn TCP tại ranh giới mạng theo [điều kiện staging](../g4/acceptance.md).

## LIFE-08 · Readiness, số liệu và dừng

Giữ [HTTP trên loopback](../../crates/posql-server/src/health.rs) nếu bật `POSQL_HEALTH_PORT`. `/live` trả 200 khi tiến trình còn phục vụ HTTP, kể cả lúc hết chỗ hoặc đang rút phiên. `/metrics` vẫn đọc được, cả hai đường đều không mở PG. Không trừ chỗ HTTP vào P hoặc S.

| Điều kiện của `/ready` | Kết quả |
|---|---|
| Đang rút phiên, P đầy hoặc S đầy | 503 ngay, bỏ qua probe mới |
| Còn P và S, riêng một IP hết I hoặc đang tạm dừng | Tiếp tục kiểm tra PG. Readiness phản ánh khả năng phục vụ chung |
| Probe khác đang giữ chỗ, probe lỗi hoặc quá 3 giây | 503. Tối đa một probe PG riêng cho tiến trình |
| Probe đúng role, TLS và bảng của hồ sơ thành công | Kiểm lại trạng thái dừng, P và S. Chỉ trả 200 nếu vẫn nhận được phiên, còn lại 503 |

**Số liệu.** A cập nhật [metrics.rs](../../crates/posql-server/src/metrics.rs). D đọc giá trị tuyệt đối của gauge và chênh lệch counter trước, sau từng ca trên cùng tiến trình. Bảng dùng tên đầy đủ của chuỗi Prometheus.

| Chuỗi | Quy tắc |
|---|---|
| `posql_preauth_active`, `posql_max_preauth`, `posql_peer_entries` | Số P đang giữ, trần P và số IP còn trong bảng, gồm bản ghi rảnh còn hiệu lực |
| `posql_sessions_active`, `posql_max_sessions`, `posql_draining` | S đang giữ từ trước khi gọi PG, trần S và cờ 0/1. Lấy cùng lúc với ba gauge trên |
| `posql_preauth_rejected_total`, `posql_peer_limit_rejected_total`, `posql_cooldown_rejected_total` | Ba lý do riêng lần lượt là đầy P, đầy I và IP đang tạm dừng. Mỗi lần chỉ tăng một chuỗi theo thứ tự kiểm tại bước nhận TCP |
| `posql_peer_evictions_total` | Số bản ghi rảnh có lịch sử còn hiệu lực bị thu hồi sớm |
| `posql_prelogin_timeouts_total`, `posql_login_timeouts_total` | Lần lượt là hết hạn đầu và hết hạn tổng sau PRELOGIN. Không đếm cùng lần vào cả hai |
| `posql_sessions_rejected_total` | LOGIN7 hợp lệ nhưng hết S. Tăng một lần dù ghi 50002 thất bại |
| `posql_login_failures_total` | Giữ cách đếm G7 cho quyết định 18456 hoặc lỗi mở PG trả 50002. Không cộng hết S hoặc từ chối TCP |

Đếm quyết định từ chối ngay khi ra quyết định. Nếu gửi lỗi bị chặn đến hạn tổng, ghi thêm một lần hết hạn tổng. Không cộng các chuỗi này để suy ra số kết nối. Giữ nguyên bộ đếm truy vấn, lệnh phiên, hàng và biểu đồ G7. Không gắn nhãn động. Log chỉ ghi loại sự kiện, mã lỗi cố định, thời gian và số tổng hợp cần thiết. Không ghi IP, cổng nguồn, tên đăng nhập, dữ liệu LOGIN7, bí mật, chuỗi kết nối, văn bản SQL, giá trị bind hoặc lỗi gốc từ thư viện.

**Rút phiên.** Khi nhận SIGTERM hoặc Ctrl-C, đặt cờ dừng cùng cơ chế đồng bộ với bước chuyển P sang S và bước vào vòng lệnh sau LOGINACK. Đóng listener TDS, báo các tác vụ đăng nhập đang chờ thoát ngay. Không chuyển thêm lượt nào. Dừng cả bước mở PG hoặc ghi LOGINACK chưa xong. Để phiên đã vào vòng lệnh tiếp tục đến khi client đóng hoặc hết `POSQL_DRAIN_SECONDS` tính từ tín hiệu. Khi hết hạn, hủy và thu các tác vụ còn lại. Dừng bộ quét IP và HTTP sau khi thu các tác vụ phiên. Đo cả đường tự đóng và đường buộc dừng. Kiểm tra PG độc lập sau khi tiến trình thoát.

## Bàn giao cho D và C

A dùng đồng hồ đơn điệu giả lập, luồng trong bộ nhớ, điểm đồng bộ tường minh và bộ mở PG giả có bộ đếm. So trạng thái ngay trước hạn, đúng hạn và sau hạn. D dùng [SqlClient](../../tests/clients/dotnet/Program.cs) với PG tạm, TLS đã xác minh và cấu hình nhỏ trên loopback. C đếm riêng `posql-poc` và `posql-probe`, đối chiếu khóa và phiên. Không dùng khoảng ngủ cố định để kết luận trạng thái.

| Mã | A kiểm độc lập | D và C kiểm trên bản ghép |
|---|---|---|
| ADM-08 | Kiểm mặc định, hai biên và cấu hình sai từng biến. PRELOGIN phân mảnh, EOM, bất kỳ lỗi trước xác thực và hết hạn ở TLS, LOGIN7, mở PG, ghi ACK. Cho hai lượt hợp lệ cùng xin chỗ S cuối, đúng một lượt gọi PG. Kiểm byte 18456 và 50002, không có LOGINACK khi lỗi | Với P=2, I=2, S=2, giữ một lượt P rồi mở một client hợp lệ cùng IP. Phiên đó đọc được và còn một lượt P. Khi đầy P, PG không tăng và phiên cũ vẫn đọc được. Sau khi P trống, giữ hai phiên S, lần đăng nhập hợp lệ kế tiếp phải nhận đúng 50002. Đóng một phiên rồi mở lại thành công |
| PEER-08 | Dùng IP giả để kiểm I, ranh giới cửa sổ, xóa lỗi khi thành công, ngưỡng, thời gian tạm dừng, lượt đã nhận, thu hồi khi bảng đầy và dọn khi hết hạn. Với P=32 và I=17, giữ 16 lượt P cùng IP, client hợp lệ thứ 17 vẫn lấy được S | Với P=2 và I=1, kiểm giới hạn cùng IP qua bộ đếm, thả chỗ rồi mở lại. Dùng ngưỡng thử 1 và hạn ngắn trên tiến trình riêng. Kiểm 18456 cho ca cấu hình đăng nhập sai đã biết, tạm dừng, phiên đang dùng vẫn đọc được và client đúng đăng nhập lại khi hết hạn. Không lưu địa chỉ hoặc dữ liệu xác thực |
| LIFE-08 | Giả lập probe chậm, đổi trạng thái giữa hai lần xét readiness, probe bận và lỗi. Kiểm nhánh hủy tại từng lần chờ, dừng trước và sau đổi chỗ, không có chỗ bị trả hai lần. So chính xác từng gauge và chênh lệch counter | Kiểm 200/503 theo bảng, hai hồ sơ SQL, mất Orders, lỗi PG, lỗi chứng chỉ, SIGTERM có đồng thời lượt P và phiên S. Kiểm phục hồi sau trả chỗ, log và metrics đã lọc. Sau khi đóng, P và S về 0 trên tiến trình còn chạy. Không còn phiên hoặc khóa thử ở PG trong 5 giây sau khi kết thúc ca. Giữ hạn hủy riêng của [CAN-07](../g7/acceptance.md) |

Trong phép thử hết S, D bổ sung kiểm tra riêng vì nhánh `capacity` hiện tại còn chấp nhận lỗi vận chuyển. Trong phép thử hết P hoặc I, xác nhận bằng số liệu gateway và số lần mở PG. Ghi cấu hình không nhạy cảm, SHA, mốc thời gian, chênh lệch bộ đếm, trạng thái PG và kết quả từng ca. Gắn nhãn riêng cho ca giả lập. Nếu vượt trần, lẫn phiên, rò thông tin hay không dọn đúng hạn, dừng xét ứng viên và quay về bản G7 đã kiểm theo [kế hoạch G8](../g8.md).
