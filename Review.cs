using System;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;

public class Candidate {
    public string path {get;set;}
    public string code {get;set;}
}
class Review {
    public Window window;
    string answer="";
    T Get<T>(string name) where T:class{return (T)window.FindName(name);}
    public string Show(){
        window.ShowDialog();
        return answer;
    }
    public Review(Window owner, Candidate[][] groups,bool project){
        using(var stream=Assembly.GetExecutingAssembly().GetManifestResourceStream("AI.xaml"))
            window=(Window)XamlReader.Load(stream);
        window.Owner=owner;
        if(project){
            Get<TextBlock>("Notice").Text="Select all batches for a complete project. Checked source or local Rust, generated modules and compiler errors go to this provider. Check for secrets. Charges may apply for translation, assembly and up to 3 repairs. Cargo builds offline without running the result.";
            Get<CheckBox>("All").Content="Select all batches";
            Get<Button>("Send").Content="Combine selected";
        }
        var provider=Get<ComboBox>("Provider");
        var endpoint=Get<TextBox>("Endpoint");
        var key=Get<PasswordBox>("Key");
        var model=Get<TextBox>("Model");
        var list=Get<ListBox>("Batches");
        var preview=Get<TextBox>("Preview");
        var all=Get<CheckBox>("All");
        var count=Get<TextBlock>("Count");
        var send=Get<Button>("Send");
        var urls=new[]{
            "https://api.openai.com/v1/chat/completions",
            "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
            "https://api.anthropic.com/v1/chat/completions",
            "https://openrouter.ai/api/v1/chat/completions",
            "http://127.0.0.1:11434/v1/chat/completions",""
        };
        endpoint.TextChanged+=delegate{key.Clear();};
        provider.SelectionChanged+=delegate{
            endpoint.IsReadOnly=provider.SelectedIndex<4;
            endpoint.Text=urls[provider.SelectedIndex];model.Clear();key.Clear();
        };
        provider.SelectedIndex=0;
        var checks=new CheckBox[groups.Length];
        Func<int[]> selection=()=>Enumerable.Range(0,groups.Length).Where(i=>checks[i].IsChecked==true).ToArray();
        Action refresh=()=>{
            var selected=selection();
            count.Text=String.Format("{0} of {1} batches   ·   {2:N0} bytes of source",selected.Length,groups.Length,
                selected.Sum(i=>groups[i].Sum(s=>Encoding.UTF8.GetByteCount(s.code))));
            send.IsEnabled=selected.Length>0;
        };
        for(int i=0;i<groups.Length;i++){
            int index=i;
            var label=String.Format("#{0}   {1} file(s)   ·   {2:N0} bytes\n{3}",i+1,groups[i].Length,groups[i].Sum(s=>Encoding.UTF8.GetByteCount(s.code)),groups[i][0].path);
            var box=new CheckBox{Content=new TextBlock{Text=label,TextTrimming=TextTrimming.CharacterEllipsis,Width=194,Foreground=System.Windows.Media.Brushes.Black,Margin=new Thickness(4,0,0,0)},Margin=new Thickness(4,6,0,6)};
            box.Click+=delegate{list.SelectedIndex=index;refresh();};
            list.Items.Add(box);checks[i]=box;
        }
        list.SelectionChanged+=delegate{
            if(list.SelectedIndex<0)return;
            preview.Text=String.Join("\r\n\r\n",groups[list.SelectedIndex].Select(f=>"--- "+f.path+" ---\r\n"+f.code));
            preview.ScrollToHome();
        };
        all.Click+=delegate{foreach(var box in checks)box.IsChecked=all.IsChecked;refresh();};
        list.SelectedIndex=0;refresh();
        send.Click+=delegate{
            Uri uri;
            if(!Uri.TryCreate(endpoint.Text.Trim(),UriKind.Absolute,out uri)||
                 !(uri.Scheme=="https"||uri.Scheme=="http"&&uri.IsLoopback)||
                 uri.UserInfo!=""||uri.Query!=""||uri.Fragment!=""||
                 String.IsNullOrWhiteSpace(model.Text)||(!uri.IsLoopback&&String.IsNullOrWhiteSpace(key.Password))){
                MessageBox.Show(window,"Enter an HTTPS endpoint, a model ID and API key. Local servers can use HTTP without a key.","RUSTY");return;
            }
            answer=new JavaScriptSerializer().Serialize(new{endpoint=endpoint.Text.Trim(),model=model.Text.Trim(),key=key.Password.Trim(),selected=selection()});
            key.Clear();window.DialogResult=true;
        };
    }
}
