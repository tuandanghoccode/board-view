# Boardview

Ứng dụng desktop đọc bo mạch để lần đường đồng, kiểm tra chân linh kiện và lưu ghi chú sửa chữa. Rust, egui và wgpu. Bản đầu dành cho Ubuntu x86-64, chạy ngoại tuyến trừ khi chủ động kiểm tra hoặc cài cập nhật.

## Mở và lần mạch

- Kéo một file `.kicad_pcb`, một ZIP Gerber hoặc thư mục chứa bộ Gerber vào cửa sổ. Có thể mở `.kicad_pro` hoặc `.kicad_sch` khi PCB cùng tên nằm cạnh nó. Cài thêm `kicad-cli` nếu cần bổ sung tên chân từ schematic. PCB vẫn mở được khi không có KiCad.
- Dùng **Ctrl+K** để tìm tên net, mã linh kiện, chân như `U1.29` hoặc chức năng chân. Bấm vào pad, đường đồng hay via để chọn. Nhấp đúp để soi gần. **N** vừa net, **I** cô lập, **Esc** bỏ chọn, **Home** vừa bo, **Alt+←** quay lại điểm trước.
- Chọn điểm đầu, bấm **Ghim A**, chọn điểm cuối rồi bấm **Tới B**. Ứng dụng tìm một lộ trình qua các đối tượng đồng giao nhau. Nếu có plane, vùng đồng được tô thay vì giả lập hướng dòng điện. Danh sách cùng net có thể bao gồm các đảo đồng rời.
- **3** chuyển giữa 2D và 3D tách lớp. Lăn chuột để phóng quanh con trỏ. Trong 2D kéo để di chuyển, **F** lật mặt, **R** xoay. Trong 3D kéo để xoay, Shift + kéo để di chuyển, chỉnh **Giãn Z** để tách lớp. Dùng hộp chọn từng lớp và nút cô lập để giảm che khuất. Chọn via để kiểm tra lớp tiếp xúc. Khoảng cách Z chỉ minh họa khi thiếu stackup.
- Trong **Ghi chú đo**, nhập mã riêng của bo trước khi ghi. Bấm lưu trước khi đổi bo hay đóng cửa sổ. Ghi chú được lưu theo nội dung thiết kế và mã bo tại `~/.local/share/board-view/notes/`. Đổi thiết kế sẽ mở bộ ghi chú khác. Ứng dụng không sửa file PCB.

## Biên dịch, kiểm tra và cài đặt

Cần Rust stable gần đây, Cargo, Git, trình liên kết C, thư viện đồ họa hệ thống, font Noto Sans hoặc DejaVu Sans, Zenity để chọn file và phiên desktop Wayland/X11.

```sh
cargo test --locked --release
bash packaging/package.sh
bash dist/board-view-linux-x86_64/install.sh
```

Hoặc giải nén `dist/board-view-linux-x86_64.tar.gz` và chạy `bash install.sh` trong thư mục vừa giải nén. Bản cài theo người dùng nằm trong `~/.local/lib/board-view`. Mở **Boardview** trong menu ứng dụng hoặc chạy từ terminal.

```sh
~/.local/bin/board-view layout.kicad_pcb
~/.local/bin/board-view board.zip --net /CLK --3d
~/.local/bin/board-view --inspect layout.kicad_pcb /CLK
```

Dùng thêm `--gl` để thử OpenGL nếu backend wgpu không hoạt động. Thêm `--screenshot /tmp/view.png` khi mở bo để chụp cửa sổ và thoát.

## Cập nhật

Mở **Cập nhật → Kiểm tra GitHub**. Trình cập nhật đọc nhánh `main` qua SSH từ `git@github.com:tuandanghoccode/board-view.git`. Khi có commit khác, kiểm tra mã commit trước khi bấm **Biên dịch và cài bản mới**. Chỉ cài mã nguồn mà bạn tin tưởng. Bước này cần SSH đã cấu hình cho GitHub, Git, Cargo, công cụ biên dịch và mạng để tải phụ thuộc. Ứng dụng kiểm tra lại commit, clone vào thư mục tạm và chạy bản dựng với Cargo.lock. Nếu nhánh đổi trước lúc tải, thao tác dừng. Mở lại Boardview sau khi cài. Cập nhật không thay đổi checkout đang làm việc.

## Phạm vi của bản 0.1

- Đọc S-expression KiCad, pad thông dụng, segment, cung được chia đoạn, via theo khoảng lớp và polygon đã đổ. Không tự đổ vùng đồng. Pad tùy biến, rãnh, đồng đồ họa và cấu trúc đặc biệt có thể bị giản lược hoặc thiếu.
- Hỗ trợ một tập con Gerber gồm thuộc tính X2, FSLAX, đơn vị mm/inch, flash C/R/O và RoundRect kiểu KiCad, track tròn, cung nhiều góc phần tư, vùng dương đơn biên và Excellon thập phân có thông tin mạ. Một bộ bo mỗi thư mục hoặc ZIP. Tổng dữ liệu văn bản đọc tối đa 96 MiB. Không hỗ trợ mọi macro, vùng xóa, lặp panel và khoan không rõ định dạng. Với bộ thiếu thuộc tính, các tên CU-xxxx được suy từ hình học. Không phỏng đoán lớp mạ nếu thiếu file khoan.
- Hình 3D dùng phép chiếu trực giao và lớp trong suốt, làm nổi via dù bị che. Độ dày và kích cỡ biểu tượng được nhấn mạnh. Ứng dụng chưa xét đầy đủ mask, khả năng chạm que đo, chập khác net hoặc net-tie. Kết quả là gợi ý từ dữ liệu thiết kế, cần đối chiếu với bo thật. Không thay thế DRC hay phép đo thông mạch.
