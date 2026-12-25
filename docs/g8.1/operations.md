# G8.1 · Tiếp nhận kết nối, log và TLS

**CHG-007 áp dụng cho ứng viên v0.7.1.** [Mã tiếp nhận TLS](../../crates/posql-tds/src/tls.rs), [bộ ghi](../../crates/posql-server/src/logging.rs) và [phép kiểm lab](../../tests/g81_lab.py) thực hiện các yêu cầu dưới đây. [Luồng A](../streams/a-tds.md#bàn-giao-g81) dùng mã `b5d0933` và [hồ sơ G8](../g8/results.md) tại `eaa4db2`. D ghi quyết định và SHA trước khi sửa. [Quy tắc v0.7](../g8/admission.md) vẫn mô tả đúng G8. Mọi phép thử dưới đây dùng mô hình trong bộ nhớ hoặc client lab hợp lệ trên loopback với PG tạm. [Staging](../g4/acceptance.md) mở 0/11.

## Đọc số liệu sau review

Trên [nhánh review](https://github.com/OrgGem/posql/tree/review/g8.1-performance) tại `6655f71`, phản hồi 18456 khi IP bị tạm dừng tăng cả tổng lần đăng nhập thất bại và bộ đếm lý do. Quy tắc đó phù hợp với [G8](../g8/admission.md), nhưng làm tăng số liệu thất bại khi không kiểm thông tin đăng nhập. Bản sửa tách các quyết định này mà vẫn giữ phản hồi TDS, bộ nhớ lịch sử và hạn chờ của IP.

| Tình huống | Bộ đếm tăng một lần |
|---|---|
| Từ chối TCP khi IP đang tạm dừng | `posql_cooldown_rejected_total` |
| LOGIN7 bị chặn do tạm dừng, kể cả lúc chuyển P sang S | `posql_login_cooldown_rejected_total`. Không cộng `posql_login_failures_total` |
| LOGIN7 bị từ chối vì cú pháp hoặc xác thực, hoặc không mở được PG | `posql_login_failures_total`. Chỉ trường hợp sai thông tin xác thực hoặc database với LOGIN7 đúng cấu trúc mới tính vào cửa sổ lỗi IP |
| Hết S sau khi xác thực | `posql_sessions_rejected_total` |
| Lỗi I/O kết thúc tác vụ phiên, gồm chờ đọc lệnh quá 60 giây, gói dở hoặc lỗi ghi | `posql_session_io_errors_total`. Đóng bình thường giữa hai lệnh, phản hồi từ chối hoàn chỉnh và dừng theo yêu cầu không tăng số này |

Đọc bộ đếm I/O cùng các bộ đếm theo giai đoạn. Một kết nối lỗi có thể đã đóng góp vào số lỗi truy vấn hoặc số lượt hủy. Không cộng chúng để suy ra số phiên khác nhau. Không ghi nội dung lỗi thô, SQL, IP hay dữ liệu người dùng. Khi quay về `6655f71`, đổi truy vấn giám sát theo phiên bản. Bộ đếm I/O chưa có ở mốc đó.

## A81.1 · V3 · LOG-81

**Ưu tiên đầu tiên.** [Vòng xử lý phiên](../../crates/posql-server/src/main.rs) và [đường truyền hàng](../../crates/posql-server/src/stream.rs) trên G8 gọi `eprintln!` trong tác vụ Tokio. G8.1 đã chuyển sang hàng đợi có giới hạn. C còn có [bản ghi chẩn đoán PG](../../crates/posql-postgres/src/profile.rs). Khi nơi nhận ghi chậm, cả ba đường cần tiếp tục phục vụ trong ngân sách hiện tại.

1. A định nghĩa sự kiện có kích thước hữu hạn với mã loại cố định và trường số. Chỉ tăng bộ đếm cho lỗi khung, TLS và kết thúc trước đăng nhập. Dùng số liệu tổng hợp cho truy vấn thành công thông thường. Giữ sự kiện hủy, rút phiên và lỗi vận hành cần cho ca hồi quy. D/C thống nhất cách chuyển sự kiện PG tới bộ ghi của server, giữ chiều phụ thuộc giữa các crate.
2. Đề xuất hàng đợi 1.024 sự kiện mỗi tiến trình, mỗi sự kiện tối đa 512 byte trước định dạng. Đo thêm chi phí quản lý hàng đợi, luồng ghi và bộ đệm. Tác vụ phục vụ chỉ thử gửi một lần, không chờ và không ghi dự phòng vào stderr. Khi đầy hoặc đầu ghi đã đóng, bỏ bản ghi và tăng bộ đếm tương ứng. Dùng một luồng ghi chuyên trách. Khi dừng chỉ chờ trong thời gian rút phiên còn lại. Tránh chờ vô hạn khi đầu ghi chưa sẵn sàng.
3. A/D chốt tên bộ đếm số lần thử ghi, số đã ghi, số bỏ và số ghi lỗi cùng gauge độ sâu. Giữ nguyên bộ đếm truy vấn, phiên và hủy kể cả khi mất log. Không gắn nhãn động hoặc thu thập IP, tên, thông tin xác thực, câu SQL, giá trị bind, dữ liệu hàng hay lỗi thư viện chưa lọc.
4. Khi bật chẩn đoán, giữ định dạng `profile=compile`, `profile=pg`, `profile=tds`. D sửa cách đọc ở [G4](../../tests/g4.py), [probe G6](../../tests/g6_load.py), [probe G7](../../tests/g7_load.py) và [chẩn đoán G7](../../tests/g7_diagnose.py). Ngoài cửa sổ đo, chờ đủ số bản ghi đã xác nhận trước khi lấy mốc đầu và cuối, có hạn chờ. Nếu thiếu mẫu, báo lượt chẩn đoán không hợp lệ và lưu chênh lệch bộ đếm. Không hạ điều kiện kiểm tra hủy hay tái dùng statement.

**Điều kiện đạt.** Mô phỏng nơi nhận bình thường, chậm, tạm dừng, ghi lỗi và phục hồi. Dùng hàng đợi nhỏ trong unit test để xác nhận trần, đường bỏ log và trình tự dừng. Khi đã xử lý hết, tổng lần thử bằng số ghi thành công cộng số bỏ và số ghi lỗi. Trong bài tích hợp có nơi nhận tạm dừng, hai hồ sơ vẫn đăng nhập, đọc trọn trang, hủy lệnh, phục vụ HTTP và rút phiên đúng hạn. Đo RSS, độ sâu đỉnh và thời gian thực tế. Khi nơi nhận bình thường, các mốc bắt buộc và mẫu chẩn đoán phải đủ.

## A81.2 · V1 · FAIR-81

Giữ ba giới hạn cho ứng viên trong lịch chấm gồm **P = 32** lượt trước xác thực toàn tiến trình, **I = 16** lượt mỗi IP và **S = 16** phiên sau xác thực. Giữ hạn PRELOGIN 3 giây và hạn tổng 10 giây từ lúc nhận TCP. A bổ sung quy tắc cố định trong [Admission](../../crates/posql-server/src/admission.rs) theo thứ tự sau.

| Điều kiện đầu tiên thỏa mãn | Quyết định |
|---|---|
| Đang rút phiên, P đầy, nguồn đang tạm dừng hoặc đã hết I | Giữ thứ tự và bộ đếm tương ứng của v0.7 |
| P ≥ 3, I < P, chỉ còn đúng một chỗ P và IP đã giữ ít nhất một chỗ P | Dành chỗ cuối cho IP chưa giữ lượt P. Đếm riêng bằng `posql_preauth_reserved_rejected_total` đề xuất |
| Còn lại | Cấp một chỗ P và một lượt IP trong cùng lần cập nhật. Không xếp hàng chờ, không hủy lượt đã cấp |

Quy tắc không thêm biến cấu hình. Với P nhỏ hơn 3 hoặc I bằng P, duy trì hành vi G8 cho mô hình một nguồn. Một IP có lịch sử rảnh vẫn có thể dùng chỗ cuối nếu hết thời gian tạm dừng. Chỉ đổi P sang S sau khi xác thực và kiểm lại hạn, trạng thái dừng, chính sách nguồn. S đầy vẫn trả 50002 cho lượt hợp lệ còn hạn, không mở PG.

**Điều kiện đạt.** Dùng trạng thái mô phỏng gồm hai nguồn đã chia nhau P−1 lượt theo giới hạn mặc định. Khi còn S, chạy lần lượt 10 lượt hợp lệ của nguồn thứ ba, giải phóng chỗ sau mỗi lượt. Yêu cầu 10/10 lượt được cấp chỗ, chuyển sang S và hoàn tất. Kiểm đồng thời hai lượt xin chỗ cuối, đúng một lượt nhận được. Đo chênh lệch bộ đếm, thời gian chờ và tỷ lệ nhận theo nhóm, kể cả NAT. Kiểm biên P = 1, 2, 3, I = 1, I = P và cấu hình mặc định. Giữ ca P = S = 2 với SqlClient của [G8](../../tests/g8_lab.py). Không thu hồi chỗ đang dùng. Không cam kết công bằng tuyệt đối khi tất cả nguồn đều chưa giữ chỗ.

[Readiness](../../crates/posql-server/src/health.rs) phản ánh sức chứa chung. Khi chỉ còn chỗ dự trữ và còn S, probe PG thành công cho phép trả 200. Khi P hoặc S đầy, đang rút phiên hay probe không đạt, trả 503. Kiểm lại sau probe. `/live` vẫn trả 200 trong thời gian HTTP hoạt động. D không dùng một lần 503 để quyết định khởi động lại tiến trình.

## A81.3 · V4 · AUTH-81

**Thay đổi cần chốt so với v0.7.** Dùng IP trực tiếp đã chuẩn hóa làm khóa. Giữ cửa sổ cố định 60 giây, mặc định 5 lỗi xác thực và 30 giây tạm dừng. Đề xuất giữ số lỗi chưa đến ngưỡng tới cuối cửa sổ kể cả sau đăng nhập hợp lệ. Khi đạt ngưỡng, bắt đầu tạm dừng và kết thúc cửa sổ cũ. Sau thời gian tạm dừng mở cửa sổ mới khi xuất hiện lỗi đầu tiên.

- Trong [login.rs](../../crates/posql-server/src/login.rs), xét lại trạng thái tạm dừng trước khi xác thực và cùng lúc chuyển P sang S. Lượt đang giữ P nhưng chưa chuyển sang S phải dừng nếu chính sách đã có hiệu lực. Sau LOGIN7 dùng phản hồi chung 18456 khi còn ghi an toàn. Phân biệt lý do bằng bộ đếm nội bộ, không cộng thêm lỗi vào cửa sổ hay kéo dài thời gian tạm dừng. Giữ nguyên các phiên đã chuyển sang S.
- Dùng mô hình trả kết quả xác thực giả và đồng hồ Tokio. Kiểm trước, đúng và sau hai biên thời gian, thành công giữa cửa sổ, chuyển trạng thái khi S đầy, nhiều lượt cùng hoàn tất, IP khác và IP dùng chung. Kiểm lịch sử 1.024 mục theo [quy tắc thu hồi](../g8/admission.md). Chỉ tính vào ngưỡng khi LOGIN7 đúng cấu trúc nhưng xác thực không đạt hoặc sai database. Giữ riêng lỗi PG, hết hạn và lỗi giao thức.
- A giữ hồ sơ kiểm thử G8 và ghi rõ hai thay đổi kỳ vọng trong G8.1. Đăng nhập hợp lệ giữ lịch sử lỗi. Lượt chưa trở thành phiên S phải tuân thủ thời gian tạm dừng. Yêu cầu phục hồi đúng hạn, không mở PG cho lượt bị từ chối, phiên cũ đọc được và giữ nguyên NOCOUNT. Đây là chính sách theo nguồn của từng tiến trình. Không suy ra số lần xác thực tối đa trong một khoảng từ số lượt đồng thời.

Giữ lịch sử lâu hơn có thể làm gián đoạn các client hợp lệ dùng chung IP qua NAT. D bổ sung chú thích trong [mẫu cấu hình](../../deploy/staging.env.example) cho `POSQL_MAX_PREAUTH`, `POSQL_MAX_PREAUTH_PER_IP`, `POSQL_PRELOGIN_SECONDS`, `POSQL_LOGIN_FAILURE_LIMIT` và `POSQL_LOGIN_COOLDOWN_SECONDS`. Để [Q-01 và Q-04](../g4/inputs.md) mở đến khi có thông tin về nguồn kết nối, số bản sao, số client dùng chung IP và ngân sách vận hành. Không tự chọn cấu hình 128/4 cho triển khai.

## A81.4 · V5 · TLS-81 và PERF-08

1. A/D chốt chính sách TDS TLS 1.2 có forward secrecy, giữ xác minh danh tính và tương thích Microsoft.Data.SqlClient 6.1.8. [Cấu hình hiện tại](../../crates/posql-server/src/config.rs) đặt phiên bản giao thức. Tuần 1 chọn cơ chế áp dụng chính sách có thể kiểm chứng trên Linux, ưu tiên khả năng cấu hình của thư viện được duy trì. Nếu không thể ràng buộc nhất quán, ghi rõ phương án thay bộ tiếp nhận TLS và chi phí trước khi ghép. Thiếu bằng chứng thực thi chính sách thì TLS-81 còn mở.
2. D kiểm binary, image dựng từ nguồn và image dựng offline theo [quy trình đóng gói](../../deploy/README.md). Kiểm chính sách hiệu lực trong từng môi trường, không dựa riêng vào thiết lập host. Ghi phiên bản thư viện, băm cấu hình, bộ mã của phiên client lab hợp lệ và kết quả đọc hai hồ sơ. A kiểm chính sách bằng unit test cho phép hoặc từ chối cấu hình. A/C/D giữ các ca TLS hai chặng và hủy qua PG. Khi cấu hình bắt buộc bị thiếu hoặc sai phải dừng khởi động có kiểm soát.
3. Khi [chẩn đoán PERF-08](performance.md), đối chiếu thời gian thiết lập phiên riêng với thời gian đọc từng trang. Theo dõi hàng đầu phía client, thời gian chờ hàng, mã hóa, ghi TLS, số gói và CPU. Các khoảng có thể chồng lấn. Không cộng các phân vị để suy ra chi phí chung. Tắt profiling khi chấm. D giữ cả ba cặp trượt của G8 và mọi kết quả chẩn đoán trong các thư mục riêng.

**Bàn giao.** Tuần 3, A gửi D SHA từng phần, bảng chuyển trạng thái, giới hạn tại đỉnh, số liệu trước và sau, kết quả mô phỏng tách khỏi kết quả client thật. C xác nhận số phiên, probe và khóa về 0 trong 5 giây sau dọn. Nếu bất kỳ điều kiện nào thiếu bằng chứng, giữ G7 `f31d5a7` làm mốc lab và dùng [quyết định chung](acceptance.md) để giao lại đúng mã.
