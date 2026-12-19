using System;
using System.IO;
using System.Diagnostics;
using System.Text;
using System.Linq;
using System.Reflection;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;

public class Entry {
    public string source {get; set;}
    public string status {get; set;}
    public string detail {get; set;}
    public string output {get; set;}
    public string color {get { return status=="converted" ? "#8BDFB9" : status=="review" ? "#FFB180" : "#A5AFBA"; }}
}
public class Report {
    public Entry[] entries {get; set;}
    public int converted, review, inspected, skipped, ai_requests, ai_drafts, repairs;
    public string project_status, project_file;
}
class Studio {
    Window window;
    string home = AppDomain.CurrentDomain.BaseDirectory;
    string destination = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),"RustyStudio","Conversions");
    string output;
    bool running;
    T Get<T>(string key) where T:class {return (T)window.FindName(key);}
    TextBox source, code;
    TextBlock summary, title, detail;
    ListBox files;
    string examples { get {return Path.Combine(home,"examples");} }
    [STAThread] static int Main(string[] args) {
        string unpack=null;
        try {
            var studio=new Studio();
            var assembly=Assembly.GetExecutingAssembly();
            if(assembly.GetManifestResourceNames().Contains("rusty.exe")){
                unpack=Path.Combine(Path.GetTempPath(),"Rusty-"+Guid.NewGuid().ToString("N"));
                Directory.CreateDirectory(Path.Combine(unpack,"examples"));
                foreach(string file in new[]{"rusty.exe","rust-toolchain","countdown.js","factorial.c","squares.py"}){
                    string folder=file=="rusty.exe"||file=="rust-toolchain"?unpack:Path.Combine(unpack,"examples");
                    using(var bytes=assembly.GetManifestResourceStream(file))
                    using(var output=new FileStream(Path.Combine(folder,file),FileMode.CreateNew,FileAccess.Write))
                        bytes.CopyTo(output);
                }
                studio.home=unpack;
            }
            if(args.Length==2 && args[0]=="--test"){
                studio.window.Width=1060;
                studio.window.Height=728;
                studio.window.ShowInTaskbar=false;
                studio.window.Left=-4000;
                studio.window.WindowStartupLocation=WindowStartupLocation.Manual;
                studio.window.Show();
                studio.Snapshot(args[1]+"-start.png");
                studio.source.Text=studio.examples;
                studio.LoadReport(studio.ConvertProject(studio.examples,args[1]));
                studio.Snapshot(args[1]+"-result.png");
                studio.Get<CheckBox>("Hybrid").IsChecked=true;
                studio.ConvertProject(studio.examples,args[1]+"-plan","0",args[1],true);
                studio.window.Close();
            }else studio.window.ShowDialog();
            return 0;
        } catch(Exception ex){
            if(args.Length==2 && args[0]=="--test") File.WriteAllText(args[1]+"-error.log",ex.ToString());
            else MessageBox.Show(ex.Message,"RUSTY");
            return 1;
        } finally {
            if(unpack!=null){
                try{
                    foreach(string file in new[]{"rusty.exe","rust-toolchain","examples/countdown.js","examples/factorial.c","examples/squares.py"})
                        File.Delete(Path.Combine(unpack,file));
                    Directory.Delete(Path.Combine(unpack,"examples"));
                    Directory.Delete(unpack);
                }catch(IOException){}catch(UnauthorizedAccessException){}
            }
        }
    }
    void Snapshot(string path, Window target=null){
        target=target??window;
        target.UpdateLayout();
        var ui=(FrameworkElement)target.Content;
        var image=new RenderTargetBitmap((int)ui.ActualWidth,(int)ui.ActualHeight,96,96,PixelFormats.Pbgra32);
        image.Render(ui);
        var encoder=new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(image));
        using(var f=File.Create(path)) encoder.Save(f);
    }
    Studio(){
        using(var s=Assembly.GetExecutingAssembly().GetManifestResourceStream("Studio.xaml"))
            window=(Window)XamlReader.Load(s);
        source=Get<TextBox>("Source"); code=Get<TextBox>("Code");
        summary=Get<TextBlock>("Summary"); title=Get<TextBlock>("Title");
        detail=Get<TextBlock>("Detail"); files=Get<ListBox>("Files");
        code.Text="pub fn v_square(v_n: i64) -> i64 {\r\n    return v_n * v_n;\r\n}\r\n\r\nfn main() {\r\n    let mut v_total = 0;\r\n    for v_i in 1..6 {\r\n        v_total += v_square(v_i);\r\n    }\r\n    println!(\"{} {}\", \"Total:\", v_total);\r\n}";
        DisplayDestination();
        var hybrid=Get<CheckBox>("Hybrid");
        var mode=Get<TextBlock>("Mode");
        string original=mode.Text;
        RoutedEventHandler update=delegate{
            bool enabled=hybrid.IsChecked==true;
            Get<CheckBox>("Project").Visibility=Get<ComboBox>("Threshold").Visibility=Get<TextBlock>("Route").Visibility=enabled?Visibility.Visible:Visibility.Collapsed;
            mode.Text=enabled?"Review batches before sending. Combine + repair builds one project from your selection.":original;
        };
        hybrid.Checked+=update;hybrid.Unchecked+=update;
        source.TextChanged+=delegate {Get<TextBlock>("Hint").Visibility=source.Text.Length==0 ? Visibility.Visible:Visibility.Hidden;};
        source.KeyDown+=(s,e)=>{if(e.Key==System.Windows.Input.Key.Enter) Start();};
        window.PreviewDragOver+=(s,e)=>{if(e.Data.GetDataPresent(DataFormats.FileDrop)){e.Effects=DragDropEffects.Copy;e.Handled=true;}};
        window.PreviewDrop+=(s,e)=>{
            if(running || !e.Data.GetDataPresent(DataFormats.FileDrop))return;
            var paths=(string[])e.Data.GetData(DataFormats.FileDrop);
            if(paths.Length==1)source.Text=paths[0];
            else MessageBox.Show("Choose one file, ZIP or folder at a time.","RUSTY");
            e.Handled=true;
        };
        Get<Button>("FilePick").Click+=delegate{
            var dialog=new Microsoft.Win32.OpenFileDialog();
            if(dialog.ShowDialog(window)==true)source.Text=dialog.FileName;
        };
        Get<Button>("FolderPick").Click+=delegate{source.Text=Folder(source.Text);};
        Get<Button>("Change").Click+=delegate{destination=Folder(destination);DisplayDestination();};
        Get<Button>("Try").Click+=delegate{source.Text=examples;Start();};
        Get<Button>("Go").Click+=delegate{Start();};
        Get<Button>("Open").Click+=delegate{if(Directory.Exists(output))Process.Start("explorer.exe",Quote(output));};
        Get<Button>("Copy").Click+=async delegate{
            var b=Get<Button>("Copy");
            try{Clipboard.SetText(code.Text);b.Content="Copied";}catch{b.Content="Retry";}
            await Task.Delay(1100);b.Content="Copy";
        };
        files.SelectionChanged+=delegate{
            var item=files.SelectedItem as Entry;
            if(item==null)return;
            title.Text=String.IsNullOrEmpty(item.output)?item.source:item.output;
            detail.Text=item.detail;detail.ToolTip=item.detail;
            try{code.Text=String.IsNullOrEmpty(item.output)?item.detail:File.ReadAllText(Path.Combine(output,item.output));}
            catch(Exception ex){code.Text=ex.Message;}
            code.ScrollToHome();
        };
    }
    void DisplayDestination(){
        var d=Get<TextBlock>("Destination");d.Text=destination;d.ToolTip=destination;
    }
    string Folder(string current){
        using(var d=new System.Windows.Forms.FolderBrowserDialog()){
            if(Directory.Exists(current))d.SelectedPath=current;
            return d.ShowDialog()==System.Windows.Forms.DialogResult.OK?d.SelectedPath:current;
        }
    }
    static string Quote(string s){
        if(s.Contains("\""))throw new Exception("Remove quotes from the path.");
        return "\""+s+new string('\\',s.Length-s.TrimEnd('\\').Length)+"\"";
    }
    Report ConvertProject(string input,string dir,string threshold=null,string test=null,bool project=false){
        Directory.CreateDirectory(Path.GetDirectoryName(dir));
        var json=new JavaScriptSerializer{MaxJsonLength=134217728};
        var info=new ProcessStartInfo(Path.Combine(home,"rusty.exe"),"convert "+Quote(input)+" --out "+Quote(dir)+(threshold==null?"":project?" --studio-project":" --studio"));
        info.WorkingDirectory=home;
        info.UseShellExecute=false;info.CreateNoWindow=true;
        info.RedirectStandardError=true;info.StandardErrorEncoding=Encoding.UTF8;
        info.RedirectStandardOutput=true;info.StandardOutputEncoding=Encoding.UTF8;
        info.RedirectStandardInput=threshold!=null;
        if(threshold!=null)info.EnvironmentVariables["RUSTY_LOCAL_KIB"]=threshold;
        using(var p=Process.Start(info)){
            if(threshold!=null){
                try{
                    var line=p.StandardOutput.ReadLine();
                    if(line!=null){
                        var groups=json.Deserialize<Candidate[][]>(line);
                        if(groups.Length>0){
                            var answer=window.Dispatcher.Invoke(new Func<string>(()=>{
                                var review=new Review(window,groups,project);
                                if(test!=null){
                                    review.window.WindowStartupLocation=WindowStartupLocation.Manual;
                                    review.window.ShowInTaskbar=false;review.window.Left=-4000;review.window.Show();
                                    Snapshot(test+"-review.png",review.window);review.window.Close();return "";
                                }
                                var res=review.Show();
                                if(res.Length>0){summary.Text=project?"Assembling and building your project…":"Waiting for AI drafts…";title.Text=project?"Selected inputs · up to 3 repairs":"Sending selected batches only";}
                                return res;
                            }));
                            var bytes=Encoding.UTF8.GetBytes(answer+"\n");
                            p.StandardInput.BaseStream.Write(bytes,0,bytes.Length);
                            p.StandardInput.BaseStream.Flush();
                        }
                    }
                }finally{p.StandardInput.Close();}
            }
            var stdout=p.StandardOutput.ReadToEndAsync();
            var error=p.StandardError.ReadToEnd();p.WaitForExit();stdout.Wait();
            if(p.ExitCode!=0)throw new Exception(error);
        }
        var report=json.Deserialize<Report>(File.ReadAllText(Path.Combine(dir,"report.json")));
        output=dir;
        return report;
    }
    void LoadReport(Report report){
        Get<StackPanel>("Intro").Visibility=Visibility.Collapsed;
        Get<Button>("Open").IsEnabled=true;
        summary.Text=String.Format("{0} converted   ·   {1} review   ·   {2} inspected   ·   {3} skipped",report.converted,report.review,report.inspected,report.skipped);
        if(report.ai_requests>0)summary.Text=report.ai_drafts+" AI draft inputs   ·   "+summary.Text;
        var rows=report.entries.OrderBy(x=>x.status=="AI draft"?0:x.status=="review"&&report.ai_requests>0?1:x.status=="converted"?2:x.status=="review"?3:4).ToList();
        if(!String.IsNullOrEmpty(report.project_status)){
            bool built=!String.IsNullOrEmpty(report.project_file);
            summary.Text=(built?"Cargo build passed":"Project needs review")+"   ·   "+report.repairs+" repairs   ·   "+report.ai_requests+" API calls";
            rows.Insert(0,new Entry{source="Combined project",status=built?"built":"review",output=built?report.project_file:"project-log.txt",detail=report.project_status});
            if(built)rows.Insert(1,new Entry{source="Assembly log",status="details",output="project-log.txt",detail="Review generated code before running."});
        }
        files.ItemsSource=rows;
        if(files.Items.Count>0)files.SelectedIndex=0;
        else{title.Text="Empty report";code.Text="No files found in this input.";detail.Text="Try another source.";}
    }
    async void Start(){
        if(running)return;
        var input=source.Text.Trim().Trim('"');
        if(input.Length==0){source.Focus();MessageBox.Show("Drop a file or enter a public GitHub URL first.","RUSTY");return;}
        var dir=Path.Combine(destination,"Rusty-"+DateTime.Now.ToString("yyyyMMdd-HHmmss-fff"));
        running=true;
        var threshold=Get<CheckBox>("Hybrid").IsChecked==true?new[]{"0","4","12","48","128"}[Get<ComboBox>("Threshold").SelectedIndex]:null;
        bool project=threshold!=null&&Get<CheckBox>("Project").IsChecked==true;
        Get<CheckBox>("Project").IsEnabled=Get<CheckBox>("Hybrid").IsEnabled=Get<ComboBox>("Threshold").IsEnabled=false;
        var buttons=new[]{"Try","FilePick","FolderPick","Go","Change","Copy"};
        foreach(var key in buttons)Get<Button>(key).IsEnabled=false;
        source.IsEnabled=false;Get<Button>("Open").IsEnabled=false;
        Get<ProgressBar>("Busy").Visibility=Visibility.Visible;
        Get<StackPanel>("Intro").Visibility=Visibility.Collapsed;
        files.ItemsSource=null;summary.Text="Translating and checking Rust…";
        title.Text="Working locally";code.Text="";detail.Text="Output will be saved in a new folder.";
        try {LoadReport(await Task.Run(()=>ConvertProject(input,dir,threshold,null,project)));}
        catch(Exception ex){summary.Text="Conversion stopped";title.Text="Details";code.Text=ex.Message;detail.Text="Check the input, output location and Rust installation.";}
        finally{
            running=false;source.IsEnabled=true;
            Get<CheckBox>("Project").IsEnabled=Get<CheckBox>("Hybrid").IsEnabled=Get<ComboBox>("Threshold").IsEnabled=true;
            foreach(var key in buttons)Get<Button>(key).IsEnabled=true;
            Get<ProgressBar>("Busy").Visibility=Visibility.Collapsed;
        }
    }
}
