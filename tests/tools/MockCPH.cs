public partial class Mock {
public bool TryGetArg<T>(string key,out T val) {val=default(T);return false;}
public void LogError(string message) {}
}
public partial class CPHInline { public Mock CPH=new Mock(); }
