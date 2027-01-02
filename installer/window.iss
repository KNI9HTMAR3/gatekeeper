{ Betterlink's own look, and the setup window in it. It lies over the standard wizard,
  whose buttons do the work and keep reacting to Enter and Escape. With high
  contrast the standard one stays. }

const
  { The palette of apps\settings\src\app.css. Colours are $BBGGRR here. }
  Surface = $1C1714;
  Footer = $13100E;
  Line = $2B2724;
  Border = $3C3936;
  Ink = $EDEAE8;
  Muted = $A89C95;
  Accent = $8AC34C;
  OnAccent = $0D1308;

  Margin = 36;
  FooterHeight = 64;
  ButtonHeight = 34;
  CornerRadius = 6;
  Samples = 4;
  FocusMargin = 2;
  CaptionColor = 35;
  CornerPreference = 33;
  RoundCorners = 2;
  QuestionWidth = 380;
  QuestionHeight = 176;
  QuestionMargin = 24;

var
  IsOwnLook, HasFailed, IsLeaving: Boolean;
  Cover, FooterPanel, Track, Bar: TPanel;
  Heading, Body: TNewStaticText;
  Primary, Secondary, Leave: TBitmapButton;
  Question: TSetupForm;

function DwmSetWindowAttribute(Window: HWND; Attribute: Cardinal; var Value: Cardinal; Size: Cardinal): Integer;
external 'DwmSetWindowAttribute@dwmapi.dll stdcall delayload';

function Mix(Under, Over: TColor; Part, Whole: Integer): TColor;
var
  Shift, Low, High: Integer;
begin
  Result := 0;
  for Shift := 0 to 2 do begin
    Low := (Under shr (Shift * 8)) and $FF;
    High := (Over shr (Shift * 8)) and $FF;
    Result := Result or ((Low + (High - Low) * Part div Whole) shl (Shift * 8));
  end;
end;

{ How much of a corner pixel lies in the circle, in samples. }
function Covered(X, Y, Radius: Integer): Integer;
var
  I, J, DX, DY, Limit: Integer;
begin
  Result := 0;
  Limit := Radius * 2 * Samples;
  for I := 0 to Samples - 1 do
    for J := 0 to Samples - 1 do begin
      DX := Limit - (2 * (X * Samples + I) + 1);
      DY := Limit - (2 * (Y * Samples + J) + 1);
      if DX * DX + DY * DY <= Limit * Limit then
        Result := Result + 1;
    end;
end;

{ Windows draws round corners with jagged edges, so they are smoothed here. }
procedure FillRound(Canvas: TCanvas; Inset, Width, Height, Radius: Integer; Fill, Under: TColor);
var
  X, Y, Right, Bottom: Integer;
  Color: TColor;
begin
  Canvas.Brush.Color := Fill;
  Canvas.Pen.Color := Fill;
  Canvas.Rectangle(Inset, Inset, Width - Inset, Height - Inset);
  Right := Width - Inset - 1;
  Bottom := Height - Inset - 1;
  for X := 0 to Radius - 1 do
    for Y := 0 to Radius - 1 do begin
      Color := Mix(Under, Fill, Covered(X, Y, Radius), Samples * Samples);
      Canvas.Pixels[Inset + X, Inset + Y] := Color;
      Canvas.Pixels[Right - X, Inset + Y] := Color;
      Canvas.Pixels[Inset + X, Bottom - Y] := Color;
      Canvas.Pixels[Right - X, Bottom - Y] := Color;
    end;
end;

function FontName(IsLarge: Boolean): String;
begin
  Result := 'Segoe UI Variable Text';
  if IsLarge then
    Result := 'Segoe UI Variable Display';
  if not FontExists(Result) then
    Result := 'Segoe UI';
end;

{ The caption is only read out by screen readers, so it is also drawn. }
procedure DrawButton(Button: TBitmapButton; Caption: String; IsPrimary: Boolean);
var
  Image: TBitmap;
  Width, Height, Radius: Integer;
begin
  Image := TBitmap.Create;
  try
    Image.Canvas.Font.Name := FontName(False);
    Image.Canvas.Font.Size := 10;
    Image.Canvas.Font.Style := [fsBold];
    Width := Image.Canvas.TextWidth(Caption) + 2 * ScaleX(18);
    Height := ScaleY(ButtonHeight);
    Radius := ScaleX(CornerRadius);
    Image.Width := Width;
    Image.Height := Height;
    if IsPrimary then begin
      FillRound(Image.Canvas, 0, Width, Height, Radius, Accent, Footer);
      Image.Canvas.Font.Color := OnAccent;
    end else begin
      FillRound(Image.Canvas, 0, Width, Height, Radius, Border, Footer);
      FillRound(Image.Canvas, ScaleX(1), Width, Height, Radius - ScaleX(1), Footer, Border);
      Image.Canvas.Font.Color := Ink;
    end;
    Image.Canvas.TextOut((Width - Image.Canvas.TextWidth(Caption)) div 2, (Height - Image.Canvas.TextHeight(Caption)) div 2, Caption);
    Button.Bitmap := Image;
  finally
    Image.Free;
  end;
  Button.Caption := Caption;
  Button.Width := Width + 2 * FocusMargin;
  Button.Height := Height + 2 * FocusMargin;
end;

{ An empty caption hides a button. }
procedure ShowButtons(PrimaryCaption, SecondaryCaption: String);
var
  Right: Integer;
begin
  Right := FooterPanel.Width - ScaleX(20);
  Primary.Visible := PrimaryCaption <> '';
  if Primary.Visible then begin
    DrawButton(Primary, PrimaryCaption, True);
    Primary.Left := Right - Primary.Width;
    Right := Primary.Left - ScaleX(6);
  end;
  Secondary.Visible := SecondaryCaption <> '';
  if Secondary.Visible then begin
    DrawButton(Secondary, SecondaryCaption, False);
    Secondary.Left := Right - Secondary.Width;
  end;
  if Primary.Visible and WizardForm.Visible then
    WizardForm.ActiveControl := Primary;
end;

procedure ShowText(Title, Text: String);
begin
  Heading.Caption := Title;
  Body.Caption := Text;
  Body.AdjustHeight;
end;

procedure ShowProgress(Position, Whole: Integer);
begin
  if not IsOwnLook or (Whole <= 0) then
    Exit;
  Bar.Width := Round(Track.Width * (Position * 1.0 / Whole));
end;

procedure ShowFailure(Text: String);
begin
  if not IsOwnLook then
    Exit;
  HasFailed := True;
  Track.Visible := False;
  ShowText(T('Betterlink was not installed'), Text);
  ShowButtons(T('Try again'), T('Close'));
end;

procedure ShowPage(PageID: Integer);
begin
  { The page only shows after the preparation has already failed. }
  if not IsOwnLook or (HasFailed and (PageID = wpPreparing)) then
    Exit;
  Track.Visible := (PageID = wpPreparing) or (PageID = wpInstalling);
  case PageID of
    wpReady: begin
      ShowText(T('Every link in the right place'), T('Betterlink opens each link in the right browser, profile or app.') + #13#10#13#10 + T('It installs for your user only. Your default browser changes only when you choose Betterlink in Windows Settings.'));
      ShowButtons(T('Install'), T('Cancel'));
    end;
    wpPreparing, wpInstalling: begin
      ShowText(T('Installing'), T('This takes a few seconds.'));
      ShowButtons('', '');
    end;
    wpFinished: begin
      ShowText(T('Betterlink is installed'), T('Open it to choose your browsers and to make it your default for links.'));
      ShowButtons(T('Open Betterlink'), T('Close'));
    end;
  end;
end;

procedure PrimaryClicked(Sender: TObject);
begin
  if HasFailed then begin
    HasFailed := False;
    WizardForm.BackButton.OnClick(WizardForm.BackButton);
  end;
  { Stopping the running version can take a moment. }
  if WizardForm.CurPageID = wpReady then
    ShowPage(wpPreparing);
  WizardForm.NextButton.OnClick(WizardForm.NextButton);
end;

procedure SecondaryClicked(Sender: TObject);
begin
  if WizardForm.CurPageID = wpFinished then begin
    { Leave without opening Betterlink. }
    if WizardForm.RunList.Items.Count > 0 then
      WizardForm.RunList.Checked[0] := False;
    WizardForm.NextButton.OnClick(WizardForm.NextButton);
  end else
    WizardForm.CancelButton.OnClick(WizardForm.CancelButton);
end;

{ Enter goes to the button that has the frame, else to the green one. }
procedure EnterInSetup(Sender: TObject);
begin
  if Secondary.Visible and (WizardForm.ActiveControl = Secondary) then
    SecondaryClicked(Sender)
  else if Primary.Visible then
    PrimaryClicked(Sender);
end;

function NewPanel(Parent: TWinControl; Left, Top, Width, Height: Integer; Color: TColor): TPanel;
begin
  Result := TPanel.Create(Parent);
  Result.Parent := Parent;
  Result.StyleElements := [];
  Result.ParentBackground := False;
  Result.BevelOuter := bvNone;
  Result.Color := Color;
  Result.SetBounds(Left, Top, Width, Height);
end;

function NewText(Parent: TPanel; Left, Top, Size: Integer; Color: TColor): TNewStaticText;
begin
  Result := TNewStaticText.Create(Parent);
  Result.Parent := Parent;
  Result.StyleElements := [];
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.ShowAccelChar := False;
  Result.Color := Surface;
  Result.Font.Color := Color;
  Result.Font.Size := Size;
  Result.SetBounds(Left, Top, Parent.Width - 2 * Left, ScaleY(28));
end;

function NewButton(Parent: TPanel; OnClick: TNotifyEvent): TBitmapButton;
begin
  Result := TBitmapButton.Create(Parent);
  Result.Parent := Parent;
  Result.BackColor := Footer;
  Result.Top := (Parent.Height - ScaleY(ButtonHeight)) div 2 - FocusMargin;
  Result.OnClick := OnClick;
end;

procedure LoadLogo(Parent: TPanel; Path: String; Left, Top: Integer);
var
  Logo: TBitmapImage;
begin
  if not FileExists(Path) then
    Exit;
  Logo := TBitmapImage.Create(Parent);
  Logo.Parent := Parent;
  Logo.BackColor := Surface;
  Logo.AutoSize := True;
  Logo.PngImage.LoadFromFile(Path);
  Logo.Left := Left;
  Logo.Top := Top;
end;

{ Files exist for the scales that Windows offers. }
function LogoName(Param: String): String;
var
  Scale, I: Integer;
  Sizes: TArrayOfInteger;
begin
  Sizes := [100, 125, 150, 175, 200, 250, 300];
  Scale := Sizes[0];
  for I := 1 to GetArrayLength(Sizes) - 1 do
    if Sizes[I] <= ScaleX(100) then
      Scale := Sizes[I];
  Result := Format('logo-%d.png', [Scale]);
end;

procedure AddLogo;
begin
  ExtractTemporaryFile(LogoName(''));
  LoadLogo(Cover, ExpandConstant('{tmp}\') + LogoName(''), ScaleX(Margin), ScaleY(84));
end;

{ Out of sight, but still there for Enter and Escape. }
procedure MoveAway(Button: TNewButton);
begin
  Button.TabStop := False;
  Button.Left := -10 * Button.Width;
end;

{ Reacts to a key only. The drawn buttons do not know Enter and Escape. }
function NewKey(Form: TSetupForm; Caption: String): TNewButton;
begin
  Result := TNewButton.Create(Form);
  Result.Parent := Form;
  Result.Caption := Caption;
  MoveAway(Result);
end;

procedure ColorTitleBar(Window: HWND);
var
  Color: Cardinal;
begin
  Color := Surface;
  try
    DwmSetWindowAttribute(Window, CaptionColor, Color, 4);
  except
    { Windows 10 keeps its own dark title bar. }
  end;
end;

procedure StayClicked(Sender: TObject);
begin
  Question.Close;
end;

procedure LeaveClicked(Sender: TObject);
begin
  IsLeaving := True;
  Question.Close;
end;

procedure EnterInQuestion(Sender: TObject);
begin
  if Question.ActiveControl = Leave then
    LeaveClicked(Sender)
  else
    StayClicked(Sender);
end;

{ Fills the borderless window that asks whether to leave. }
procedure DrawQuestion(Title, Text, StayCaption, LeaveCaption: String);
var
  Page, Foot: TPanel;
  Head, Detail: TNewStaticText;
  Stay: TBitmapButton;
  Enter: TNewButton;
  Width, Bottom, Edge: Integer;
  Corners: Cardinal;
begin
  Question.BorderStyle := bsNone;
  Question.Caption := Title;
  Question.Color := Border;
  Question.ClientWidth := ScaleX(QuestionWidth);
  Question.ClientHeight := ScaleY(QuestionHeight);
  Width := Question.ClientWidth - 2;
  Bottom := Question.ClientHeight - ScaleY(FooterHeight);
  Edge := ScaleX(QuestionMargin);
  Page := NewPanel(Question, 1, 1, Width, Bottom - 1, Surface);
  Foot := NewPanel(Question, 1, Bottom, Width, ScaleY(FooterHeight) - 1, Footer);
  NewPanel(Foot, 0, 0, Width, 1, Line);
  Head := NewText(Page, Edge, ScaleY(22), 13, Ink);
  Head.Font.Name := FontName(True);
  Head.Font.Style := [fsBold];
  Head.Caption := Title;
  Detail := NewText(Page, Edge, ScaleY(52), 10, Muted);
  Detail.Font.Name := FontName(False);
  Detail.Caption := Text;
  Detail.AdjustHeight;
  Leave := NewButton(Foot, @LeaveClicked);
  Stay := NewButton(Foot, @StayClicked);
  DrawButton(Stay, StayCaption, True);
  DrawButton(Leave, LeaveCaption, False);
  Stay.Left := Width - ScaleX(20) - Stay.Width;
  Leave.Left := Stay.Left - ScaleX(6) - Leave.Width;
  Enter := NewKey(Question, StayCaption);
  Enter.Default := True;
  Enter.OnClick := @EnterInQuestion;
  with NewKey(Question, StayCaption) do begin
    Cancel := True;
    ModalResult := mrCancel;
  end;
  { So that no button has a frame before Tab is pressed. }
  Question.ActiveControl := Enter;
  Corners := RoundCorners;
  try
    DwmSetWindowAttribute(Question.Handle, CornerPreference, Corners, 4);
  except
    { Windows 10 has square corners. }
  end;
end;

{ Lies over the setup window until it is answered. }
function WantsToLeave: Boolean;
begin
  Question := CreateCustomForm(ScaleX(QuestionWidth), ScaleY(QuestionHeight), False, False);
  try
    if WizardForm.CurPageID = wpInstalling then
      DrawQuestion(T('Stop installing?'), T('Betterlink is only partly installed. You can run this setup again at any time.'), T('Keep installing'), T('Stop'))
    else
      DrawQuestion(T('Leave setup?'), T('Nothing has been changed yet. You can run this setup again at any time.'), T('Stay'), T('Leave'));
    Question.FlipAndCenterIfNeeded(True, WizardForm, False);
    IsLeaving := False;
    Question.ShowModal;
    Result := IsLeaving;
  finally
    Question.Free;
  end;
end;

procedure CreateOwnLook;
var
  Bottom: Integer;
begin
  IsOwnLook := not HighContrastActive;
  if not IsOwnLook then
    Exit;
  WizardForm.Caption := ExpandConstant('{#AppName} {#AppVersion}');
  Bottom := WizardForm.ClientHeight - ScaleY(FooterHeight);
  Cover := NewPanel(WizardForm, 0, 0, WizardForm.ClientWidth, Bottom, Surface);
  FooterPanel := NewPanel(WizardForm, 0, Bottom, WizardForm.ClientWidth, ScaleY(FooterHeight), Footer);
  NewPanel(FooterPanel, 0, 0, FooterPanel.Width, 1, Line);
  AddLogo;
  Heading := NewText(Cover, ScaleX(Margin), ScaleY(180), 15, Ink);
  Heading.Font.Name := FontName(True);
  Heading.Font.Style := [fsBold];
  Body := NewText(Cover, ScaleX(Margin), ScaleY(212), 10, Muted);
  Body.Font.Name := FontName(False);
  Track := NewPanel(Cover, ScaleX(Margin), ScaleY(250), Cover.Width - 2 * ScaleX(Margin), ScaleY(4), Border);
  Bar := NewPanel(Track, 0, 0, 0, Track.Height, Accent);
  Secondary := NewButton(FooterPanel, @SecondaryClicked);
  Primary := NewButton(FooterPanel, @PrimaryClicked);
  MoveAway(WizardForm.NextButton);
  MoveAway(WizardForm.BackButton);
  MoveAway(WizardForm.CancelButton);
  WizardForm.NextButton.Default := False;
  with NewKey(WizardForm, T('Continue')) do begin
    Default := True;
    OnClick := @EnterInSetup;
  end;
  WizardForm.OuterNotebook.Visible := False;
  Cover.BringToFront;
  FooterPanel.BringToFront;
  ColorTitleBar(WizardForm.Handle);
end;
