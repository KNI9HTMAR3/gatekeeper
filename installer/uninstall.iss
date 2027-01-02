{ Uninstalling in the look of the setup. Started by the user, the uninstaller
  starts itself once more without its own questions, and this window asks
  instead. With high contrast, or without a window, the standard way stays. }

const
  CardWidth = 440;
  CardHeight = 300;
  AskParam = '/ASK=1';

var
  Card: TSetupForm;
  CardPage, CardFoot, CardShade: TPanel;
  CardHead, CardText, CardChoice: TNewStaticText;
  CardYes, CardNo, CardBox: TBitmapButton;
  CardEnter: TNewButton;
  IsAgreed, IsTicked, DeletesData, IsRemoved: Boolean;

function IsOwnUninstall: Boolean;
begin
  Result := ExpandConstant('{param:ASK|0}') = '1';
end;

procedure YesClicked(Sender: TObject);
begin
  IsAgreed := True;
  Card.Close;
end;

procedure NoClicked(Sender: TObject);
begin
  Card.Close;
end;

{ A box with a tick, and for screen readers also in words. }
procedure DrawBox;
var
  Image: TBitmap;
  Size, I, Thick: Integer;
begin
  Size := ScaleX(18);
  Thick := ScaleX(2);
  Image := TBitmap.Create;
  try
    Image.Width := Size;
    Image.Height := Size;
    if IsTicked then begin
      FillRound(Image.Canvas, 0, Size, Size, ScaleX(4), Accent, Surface);
      Image.Canvas.Pen.Color := OnAccent;
      for I := 0 to Thick - 1 do begin
        Image.Canvas.MoveTo(Size * 4 div 18, Size * 9 div 18 + I);
        Image.Canvas.LineTo(Size * 8 div 18, Size * 13 div 18 + I);
        Image.Canvas.LineTo(Size * 15 div 18, Size * 5 div 18 + I);
      end;
    end else begin
      FillRound(Image.Canvas, 0, Size, Size, ScaleX(4), Border, Surface);
      FillRound(Image.Canvas, ScaleX(1), Size, Size, ScaleX(3), Surface, Border);
    end;
    CardBox.Bitmap := Image;
  finally
    Image.Free;
  end;
  CardBox.Caption := CardChoice.Caption;
  if IsTicked then
    CardBox.Caption := CardChoice.Caption + T(', ticked');
end;

procedure BoxClicked(Sender: TObject);
begin
  IsTicked := not IsTicked;
  DrawBox;
end;

procedure EnterInCard(Sender: TObject);
begin
  if Card.ActiveControl = CardBox then
    BoxClicked(Sender)
  else if CardNo.Visible and (Card.ActiveControl = CardNo) then
    NoClicked(Sender)
  else
    YesClicked(Sender);
end;

procedure CreateCard;
var
  Width, Bottom, Edge: Integer;
begin
  Card := CreateCustomForm(ScaleX(CardWidth), ScaleY(CardHeight), False, False);
  Card.Caption := ExpandConstant('{#AppName}');
  Card.Color := Surface;
  Width := Card.ClientWidth;
  Bottom := Card.ClientHeight - ScaleY(FooterHeight);
  Edge := ScaleX(Margin);
  CardPage := NewPanel(Card, 0, 0, Width, Bottom, Surface);
  CardFoot := NewPanel(Card, 0, Bottom, Width, ScaleY(FooterHeight), Footer);
  CardShade := NewPanel(CardFoot, 0, 0, Width, 1, Line);
  { Kept in memory, as the file goes before the last message. }
  LoadLogo(CardPage, ExpandConstant('{app}\logo.png'), Edge, ScaleY(28));
  CardHead := NewText(CardPage, Edge, ScaleY(102), 15, Ink);
  CardHead.Font.Name := FontName(True);
  CardHead.Font.Style := [fsBold];
  CardText := NewText(CardPage, Edge, ScaleY(134), 10, Muted);
  CardText.Font.Name := FontName(False);
  CardBox := NewButton(CardPage, @BoxClicked);
  CardBox.BackColor := Surface;
  CardBox.SetBounds(Edge - FocusMargin, ScaleY(194), ScaleX(18) + 2 * FocusMargin, ScaleX(18) + 2 * FocusMargin);
  CardChoice := NewText(CardPage, Edge + ScaleX(28), ScaleY(194) + FocusMargin, 10, Ink);
  CardChoice.Font.Name := FontName(False);
  CardChoice.Width := Width - 2 * Edge - ScaleX(28);
  CardChoice.OnClick := @BoxClicked;
  CardYes := NewButton(CardFoot, @YesClicked);
  CardNo := NewButton(CardFoot, @NoClicked);
  CardEnter := NewKey(Card, T('Continue'));
  CardEnter.Default := True;
  CardEnter.OnClick := @EnterInCard;
  with NewKey(Card, T('Cancel')) do begin
    Cancel := True;
    ModalResult := mrCancel;
  end;
  ColorTitleBar(Card.Handle);
end;

{ Returns whether the green button was chosen. Empty captions hide their part. }
function ShowCard(Title, Text, Choice, YesCaption, NoCaption: String): Boolean;
var
  Top: Integer;
begin
  CardHead.Caption := Title;
  CardText.Caption := Text;
  CardText.AdjustHeight;
  { Some languages need one more line. }
  Top := CardText.Top + CardText.Height + ScaleY(8);
  if Top < ScaleY(194) then
    Top := ScaleY(194);
  CardBox.Top := Top;
  CardChoice.Top := Top + FocusMargin;
  CardChoice.Caption := Choice;
  CardChoice.Visible := Choice <> '';
  CardBox.Visible := Choice <> '';
  DrawBox;
  DrawButton(CardYes, YesCaption, True);
  CardYes.Left := CardFoot.Width - ScaleX(20) - CardYes.Width;
  CardNo.Visible := NoCaption <> '';
  if CardNo.Visible then begin
    DrawButton(CardNo, NoCaption, False);
    CardNo.Left := CardYes.Left - ScaleX(6) - CardNo.Width;
  end;
  IsAgreed := False;
  Card.ActiveControl := CardEnter;
  Card.ShowModal;
  Result := IsAgreed;
end;

{ Something went wrong. }
procedure Tell(Text: String);
begin
  if Card <> nil then
    ShowCard(T('Betterlink was not uninstalled'), Text, '', T('Close'), '')
  else
    SuppressibleMsgBox(Text, mbError, MB_OK, IDOK);
end;

{ The first copy has to be gone before the second can use its files. }
procedure StartOwnUninstall;
var
  Ignored: Integer;
begin
  Exec(ExpandConstant('{uninstallexe}'), '/SILENT ' + AskParam, '', SW_SHOWNORMAL, ewNoWait, Ignored);
end;

function InitializeUninstall: Boolean;
begin
  Result := True;
  if IsOwnUninstall then begin
    CreateCard;
    Result := ShowCard(T('Uninstall Betterlink?'), T('Your browsers stay as they are. Your settings and link history are kept in case you install it again.'), T('Delete my settings and history too'), T('Uninstall'), T('Cancel'));
    DeletesData := IsTicked;
  end else if not UninstallSilent and not HighContrastActive then begin
    StartOwnUninstall;
    Result := False;
  end;
end;

{ The standard window while the files go, in the same colours. }
procedure InitializeUninstallProgressForm;
var
  Page: TPanel;
  Title, Text: TNewStaticText;
begin
  if not IsOwnUninstall then
    Exit;
  Page := NewPanel(UninstallProgressForm, 0, 0, UninstallProgressForm.ClientWidth, UninstallProgressForm.ClientHeight, Surface);
  LoadLogo(Page, ExpandConstant('{app}\logo.png'), ScaleX(Margin), ScaleY(28));
  Title := NewText(Page, ScaleX(Margin), ScaleY(102), 15, Ink);
  Title.Font.Name := FontName(True);
  Title.Font.Style := [fsBold];
  Title.Caption := T('Uninstalling');
  Text := NewText(Page, ScaleX(Margin), ScaleY(134), 10, Muted);
  Text.Font.Name := FontName(False);
  Text.Caption := T('This takes a few seconds.');
  Page.BringToFront;
  UninstallProgressForm.Caption := ExpandConstant('{#AppName}');
  ColorTitleBar(UninstallProgressForm.Handle);
end;

procedure DeinitializeUninstall;
var
  Ignored: Integer;
begin
  if not IsRemoved or (Card = nil) then
    Exit;
  if ShowCard(T('Betterlink is uninstalled'), T('Choose which browser opens your links from now on in Windows Settings.'), '', T('Choose a browser'), T('Close')) then
    ShellExec('open', 'ms-settings:defaultapps', '', '', SW_SHOWNORMAL, ewNoWait, Ignored);
end;
