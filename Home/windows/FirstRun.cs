using System;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using static Lang;

sealed class FirstRun : Window
{
    readonly Model model;
    readonly CheckBox startup, mouse;
    readonly bool moving;
    public FirstRun(Model model, string previous = null)
    {
        this.model = model;
        moving = previous != null;
        Title = "Cat Cursor Home";
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        Width = Math.Min(460, SystemParameters.WorkArea.Width);
        MaxHeight = SystemParameters.WorkArea.Height;
        SizeToContent = SizeToContent.Height;
        ResizeMode = ResizeMode.NoResize;
        Background = Brushes.White;
        FontFamily = new FontFamily("Segoe UI");
        var panel = new StackPanel { Margin = new Thickness(26,20,26,22) };
        Content = new ScrollViewer { Content = panel, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        panel.Children.Add(new TextBlock { Text = L(moving ? "setup.move" : "setup.title"), FontSize = 23, FontWeight = FontWeights.SemiBold });
        CheckBox Option(string label, string note)
        {
            var box = new CheckBox { Content = L(label), IsChecked = true, FontSize = 15, FontWeight = FontWeights.SemiBold,
                VerticalContentAlignment = VerticalAlignment.Center, Margin = new Thickness(0,20,0,4) };
            panel.Children.Add(box);
            panel.Children.Add(new TextBlock { Text = L(note), TextWrapping = TextWrapping.Wrap, Foreground = Brushes.DimGray,
                Margin = new Thickness(21,0,0,0), FontSize = 14 });
            return box;
        }
        if (moving)
        {
            panel.Children.Add(new TextBlock { Text = L("setup.paths") + "\n" + previous + "\n→ " + System.Windows.Forms.Application.ExecutablePath,
                TextWrapping = TextWrapping.Wrap, FontSize = 13, Margin = new Thickness(0,14,0,0) });
        }
        startup = Option("cursor.startup",moving ? "setup.moveNote" : "cursor.startNote");
        mouse = Option("cursor.mouse","cursor.mouseNote");
        if (moving) mouse.IsChecked = model.mouseActions;
        panel.Children.Add(new TextBlock { Text = L("setup.note"), TextWrapping = TextWrapping.Wrap, FontSize = 13, Margin = new Thickness(0,20,0,18) });
        var launch = new Button { Content = L("setup.launch"), Padding = new Thickness(20,8,20,8), FontSize = 15,
            Background = new SolidColorBrush(Color.FromRgb(181,42,70)), Foreground = Brushes.White, BorderThickness = new Thickness(0) };
        launch.Click += Apply;
        panel.Children.Add(launch);
    }
    void Apply(object sender, RoutedEventArgs args)
    {
        var next = model.set.Copy();
        next.mouseActions = mouse.IsChecked == true;
        try { Store.Write("settings.json", next); }
        catch (Exception e) when (LoginStart.AccessError(e)) {
            MessageBox.Show(this, L("cursor.mouseError") + "\n" + e.Message, Title);
            return;
        }
        model.set = next;
        try {
            if (startup.IsChecked == true || (!moving && LoginStart.Enabled()))
                LoginStart.Set(startup.IsChecked == true);
        }
        catch (Exception e) when (LoginStart.AccessError(e)) {
            MessageBox.Show(this, L("cursor.startError") + "\n" + e.Message, Title);
        }
        DialogResult = true;
    }
}
